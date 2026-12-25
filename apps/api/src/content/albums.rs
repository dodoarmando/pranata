//! Albums: an ordered set of captioned photos with a short description and the
//! day the event was held (D-23). Photo operations follow the edit rule of the
//! Album and purge while it is Published, but carry no `updated_at` and leave
//! the Album's untouched, so an open Album form never turns stale because of
//! them. The shared rules live in [`crate::content`].

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ContentAuthor, ContentKind, ContentStatus, iso_date_opt, lock_item, optional_text, search_text,
    slug, validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{ContentId, UserId},
    media::{self, MediaAsset, MediaRef, MediaVariant},
    ordering,
    writes::{self, Outcome, enqueue_purge, invalid},
};

const KIND: ContentKind = ContentKind::Album;
const DESCRIPTION_MAX: usize = 500;
const CAPTION_MAX: usize = 200;
/// Photos an Album holds at most.
pub const PHOTOS_MAX: usize = 300;
/// Albums per public page.
pub const PUBLIC_PAGE: i64 = 12;
/// Photos on the sign-in carousel at most.
pub const SIGN_IN_PHOTOS: i64 = 5;

/// A photo of an Album as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct AlbumPhoto {
    /// Reported while the image is still processing too, with no variants yet.
    pub asset: MediaAsset,
    pub caption: Option<String>,
}

/// An Album as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Album {
    pub id: ContentId,
    pub title: String,
    pub description: Option<String>,
    /// The day the event was held.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub held_on: Option<Date>,
    /// In their order.
    pub photos: Vec<AlbumPhoto>,
    pub status: ContentStatus,
    pub slug: Option<String>,
    pub author: ContentAuthor,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub first_published_at: Option<OffsetDateTime>,
    /// Opaque value; send back exactly as received. Photo operations do not
    /// change it.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// Whether the signed-in User may edit it (D-23).
    pub can_edit: bool,
}

/// A new Album, saved as a Draft by its author, without photos.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewAlbum {
    /// Trimmed, 1 to 150 characters.
    pub title: String,
    /// At most 500 characters, or `null` for none.
    pub description: Option<String>,
    /// `YYYY-MM-DD`, or `null` for none.
    pub held_on: Option<String>,
}

/// Every field of an Album but its photos. The nullable fields are required
/// too: `null` clears one, a missing key is a 422 (`required`).
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AlbumUpdate {
    pub title: String,
    /// At most 500 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub description: Option<Option<String>>,
    /// `YYYY-MM-DD`, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub held_on: Option<Option<String>>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Image assets to append, in the wanted order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewAlbumPhotos {
    /// At most 300 photos fit in an Album; one already in it is ignored.
    pub asset_ids: Vec<Uuid>,
}

/// The caption of one photo.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PhotoCaption {
    /// At most 200 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub caption: Option<Option<String>>,
}

/// The assets of every photo of an Album, in the wanted order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PhotoOrder {
    pub ids: Vec<Uuid>,
}

/// A photo on a public page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicPhoto {
    pub photo: MediaRef,
    pub caption: Option<String>,
}

/// A Published Album in a public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicAlbumSummary {
    pub slug: String,
    pub title: String,
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub held_on: Option<Date>,
    /// The first ready photo; `null` while none is ready.
    pub cover: Option<MediaRef>,
    /// Ready photos only.
    pub photo_count: i64,
}

/// One public page of Albums, newest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicAlbumPage {
    pub items: Vec<PublicAlbumSummary>,
    pub total: i64,
}

/// A Published Album on its own page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicAlbum {
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub held_on: Option<Date>,
    /// Ready photos only, in order.
    pub photos: Vec<PublicPhoto>,
}

/// What a public address of an Album leads to: the Album, or its current Slug
/// when the address is an old one (D-25).
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PublicAlbumLookup {
    Found { item: Box<PublicAlbum> },
    Moved { slug: String },
}

/// The validated fields of a write.
struct Fields {
    title: String,
    description: Option<String>,
    held_on: Option<Date>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    description: Option<&'a str>,
    held_on: Option<String>,
}

fn iso(date: Option<Date>) -> Option<String> {
    date.and_then(|date| date.format(&Iso8601::DATE).ok())
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            description: self.description.as_deref(),
            held_on: iso(self.held_on),
        }
    }
}

fn validated(
    title: &str,
    description: Option<String>,
    held_on: Option<String>,
) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let description = optional_text("description", description, DESCRIPTION_MAX, &mut errors);
    let held_on = held_on
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
        .and_then(|text| {
            let date = Date::parse(&text, &Iso8601::DATE).ok();
            if date.is_none() {
                errors.push(invalid("held_on", "invalid"));
            }
            date
        });
    if errors.is_empty() {
        Ok(Fields {
            title,
            description,
            held_on,
        })
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// A caption as sent: trimmed, at most 200 characters, blank is none.
fn validated_caption(caption: Option<String>) -> Result<Option<String>, ApiError> {
    let mut errors = Vec::new();
    let caption = optional_text("caption", caption, CAPTION_MAX, &mut errors);
    if errors.is_empty() {
        Ok(caption)
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// The variants of `ids`, narrowest first, read in the caller's transaction.
async fn variants_of(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<MediaVariant>>, ApiError> {
    let rows = sqlx::query!(
        "SELECT asset_id, width, path FROM media_variants
         WHERE asset_id = ANY($1) ORDER BY asset_id, width",
        ids
    )
    .fetch_all(conn)
    .await
    .context("reading the photo variants")?;
    let mut map: HashMap<Uuid, Vec<MediaVariant>> = HashMap::new();
    for row in rows {
        map.entry(row.asset_id).or_default().push(MediaVariant {
            width: row.width,
            url: media::variant_url(&row.path),
        });
    }
    Ok(map)
}

/// The admin lists' covers: `assets` as references with the variants they
/// have, read in the caller's transaction.
pub(super) async fn covers(
    conn: &mut PgConnection,
    assets: &[Uuid],
) -> Result<HashMap<Uuid, MediaRef>, ApiError> {
    let mut variants = variants_of(conn, assets).await?;
    Ok(assets
        .iter()
        .map(|id| {
            (
                *id,
                MediaRef {
                    id: *id,
                    alt: None,
                    variants: variants.remove(id).unwrap_or_default(),
                },
            )
        })
        .collect())
}

/// An Album as `actor` sees it in the editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<Album, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.slug, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  a.description, a.held_on
           FROM content_items c
           JOIN albums a ON a.item_id = c.id
           JOIN users u ON u.id = c.author_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the album")?
    .ok_or(ApiError::NotFound("content_not_found"))?;
    let photos = sqlx::query!(
        "SELECT p.asset_id, p.caption, m.kind, m.status, m.width, m.height
         FROM album_photos p
         JOIN media_assets m ON m.id = p.asset_id
         WHERE p.album_id = $1
         ORDER BY p.position, p.asset_id",
        id.0
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the album photos")?;
    let asset_ids: Vec<Uuid> = photos.iter().map(|photo| photo.asset_id).collect();
    let mut variants = variants_of(conn, &asset_ids).await?;
    let photos = photos
        .into_iter()
        .map(|photo| AlbumPhoto {
            asset: MediaAsset {
                id: photo.asset_id,
                kind: photo.kind,
                status: photo.status,
                width: photo.width,
                height: photo.height,
                variants: variants.remove(&photo.asset_id).unwrap_or_default(),
            },
            caption: photo.caption,
        })
        .collect();
    let status = ContentStatus::from_db(&row.status)?;
    let state = ItemState {
        author: row.author_id,
        status,
    };
    Ok(Album {
        id,
        title: row.title,
        description: row.description,
        held_on: row.held_on,
        photos,
        status,
        slug: row.slug,
        author: ContentAuthor {
            id: row.author_id,
            display_name: row.display_name,
        },
        first_published_at: row.first_published_at,
        updated_at: row.updated_at,
        can_edit: workflow::can_edit(actor, &state).is_ok(),
    })
}

/// An Album for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(db: &PgPool, actor: &Actor, id: ContentId) -> Result<Album, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id).await
}

/// Save a new Album as a Draft by `actor`. Nothing public changes, so nothing
/// is purged.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field
/// `description`, code `text_too_long`; field `held_on`, code `invalid`).
pub async fn create(db: &PgPool, actor: &Actor, input: NewAlbum) -> Result<Album, ApiError> {
    let fields = validated(&input.title, input.description, input.held_on)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO content_items (kind, title, author_id, search_text)
           VALUES ($1, $2, $3, $4) RETURNING id AS "id: ContentId""#,
        KIND.as_str(),
        fields.title,
        actor.id.0,
        search_text(&[&fields.title]),
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the content item")?;
    sqlx::query!(
        "INSERT INTO albums (item_id, description, held_on) VALUES ($1, $2, $3)",
        id.0,
        fields.description,
        fields.held_on,
    )
    .execute(&mut *tx)
    .await
    .context("saving the album")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Created album {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the album")?;
    Ok(created)
}

/// Replace the fields of an Album. The edit rule is checked under the row lock
/// before the stale check. Purges only while it is Published.
///
/// # Errors
/// 422 as for [`create`], and `required` for a missing `description` or
/// `held_on`; 404 `content_not_found`; 403 `content_not_editable`; 409
/// `stale_write`.
pub async fn update(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: AlbumUpdate,
) -> Result<Outcome<Album>, ApiError> {
    let mut missing = Vec::new();
    if input.description.is_none() {
        missing.push(invalid("description", "required"));
    }
    if input.held_on.is_none() {
        missing.push(invalid("held_on", "required"));
    }
    if !missing.is_empty() {
        return Err(ApiError::Validation(missing));
    }
    let fields = validated(
        &input.title,
        input.description.flatten(),
        input.held_on.flatten(),
    )?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        "SELECT description, held_on FROM albums WHERE item_id = $1",
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the album")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            description: before.description.as_deref(),
            held_on: iso(before.held_on),
        },
        &fields.tracked(),
    );
    if changes.is_empty() {
        let value = detail(&mut tx, actor, id).await?;
        return writes::unchanged(tx, value).await;
    }
    sqlx::query!(
        "UPDATE content_items SET title = $2, search_text = $3, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        fields.title,
        search_text(&[&fields.title]),
    )
    .execute(&mut *tx)
    .await
    .context("updating the content item")?;
    sqlx::query!(
        "UPDATE albums SET description = $2, held_on = $3 WHERE item_id = $1",
        id.0,
        fields.description,
        fields.held_on,
    )
    .execute(&mut *tx)
    .await
    .context("updating the album")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Updated album {}", fields.title),
            changes,
            residents: &[],
        },
    )
    .await?;
    let purge_job = if item.status == ContentStatus::Published {
        Some(enqueue_purge(&mut tx).await?)
    } else {
        None
    };
    let value = detail(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the album")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// Lock the Album and check that `actor` may edit it: the start of every
/// photo operation.
async fn lock_for_photos(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<super::LockedItem, ApiError> {
    let item = lock_item(conn, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    Ok(item)
}

/// An Audit Entry about a photo operation, and the purge job while the Album
/// is Published.
async fn record_photo_write(
    conn: &mut PgConnection,
    actor: &Actor,
    item: &super::LockedItem,
    summary: String,
    changes: Vec<FieldChange>,
) -> Result<Option<i64>, ApiError> {
    super::record(conn, actor, AuditAction::Update, item, summary, changes).await?;
    if item.status == ContentStatus::Published {
        Ok(Some(enqueue_purge(conn).await?))
    } else {
        Ok(None)
    }
}

fn count_change(before: usize, after: usize) -> FieldChange {
    FieldChange {
        field: "photo_count".to_owned(),
        before: before.into(),
        after: after.into(),
        sensitive: false,
    }
}

/// Append photos to the end of an Album, in the given order. A photo already
/// in it is ignored; nothing new is a write that changes nothing. Does not
/// change the Album's `updated_at`.
///
/// # Errors
/// 422 `validation_failed` (field `asset_ids`, codes `photo_not_image`,
/// `too_many_photos`); 404 `content_not_found`; 403 `content_not_editable`.
pub async fn add_photos(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: NewAlbumPhotos,
) -> Result<Outcome<Album>, ApiError> {
    let mut seen = HashSet::new();
    let wanted: Vec<Uuid> = input
        .asset_ids
        .into_iter()
        .filter(|asset| seen.insert(*asset))
        .collect();
    if wanted.len() > PHOTOS_MAX {
        return Err(ApiError::Validation(vec![invalid(
            "asset_ids",
            "too_many_photos",
        )]));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    let images = sqlx::query_scalar!(
        r#"SELECT count(*) AS "images!" FROM media_assets
           WHERE id = ANY($1) AND kind = 'image'"#,
        &wanted
    )
    .fetch_one(&mut *tx)
    .await
    .context("checking the photos")?;
    if usize::try_from(images).ok() != Some(wanted.len()) {
        return Err(ApiError::Validation(vec![invalid(
            "asset_ids",
            "photo_not_image",
        )]));
    }
    let item = lock_for_photos(&mut tx, actor, id).await?;
    let present: HashSet<Uuid> = sqlx::query_scalar!(
        "SELECT asset_id FROM album_photos WHERE album_id = $1",
        id.0
    )
    .fetch_all(&mut *tx)
    .await
    .context("reading the album photos")?
    .into_iter()
    .collect();
    let new: Vec<Uuid> = wanted
        .into_iter()
        .filter(|asset| !present.contains(asset))
        .collect();
    if new.is_empty() {
        let value = detail(&mut tx, actor, id).await?;
        return writes::unchanged(tx, value).await;
    }
    if present.len() + new.len() > PHOTOS_MAX {
        return Err(ApiError::Validation(vec![invalid(
            "asset_ids",
            "too_many_photos",
        )]));
    }
    let first = sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX(position) + 1, 0) AS "position!"
           FROM album_photos WHERE album_id = $1"#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the last position")?;
    let positions: Vec<i32> = (first..).take(new.len()).collect();
    sqlx::query!(
        "INSERT INTO album_photos (album_id, asset_id, position)
         SELECT $1, t.asset_id, t.position
         FROM unnest($2::uuid[], $3::int[]) AS t(asset_id, position)",
        id.0,
        &new,
        &positions,
    )
    .execute(&mut *tx)
    .await
    .context("adding the photos")?;
    let purge_job = record_photo_write(
        &mut tx,
        actor,
        &item,
        format!("Added {} photos to album {}", new.len(), item.title),
        vec![count_change(present.len(), present.len() + new.len())],
    )
    .await?;
    let value = detail(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the photos")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// Set the caption of one photo.
///
/// # Errors
/// 422 `validation_failed` (field `caption`, codes `required`,
/// `text_too_long`); 404 `content_not_found` or `album_photo_not_found`; 403
/// `content_not_editable`.
pub async fn set_caption(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    asset: Uuid,
    input: PhotoCaption,
) -> Result<Outcome<()>, ApiError> {
    let Some(caption) = input.caption else {
        return Err(ApiError::Validation(vec![invalid("caption", "required")]));
    };
    let caption = validated_caption(caption)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_for_photos(&mut tx, actor, id).await?;
    let before = sqlx::query_scalar!(
        "SELECT caption FROM album_photos WHERE album_id = $1 AND asset_id = $2",
        id.0,
        asset
    )
    .fetch_optional(&mut *tx)
    .await
    .context("reading the photo")?
    .ok_or(ApiError::NotFound("album_photo_not_found"))?;
    if before == caption {
        return writes::unchanged(tx, ()).await;
    }
    sqlx::query!(
        "UPDATE album_photos SET caption = $3 WHERE album_id = $1 AND asset_id = $2",
        id.0,
        asset,
        caption,
    )
    .execute(&mut *tx)
    .await
    .context("saving the caption")?;
    let change = FieldChange {
        field: "caption".to_owned(),
        before: before.map_or(serde_json::Value::Null, serde_json::Value::String),
        after: caption.map_or(serde_json::Value::Null, serde_json::Value::String),
        sensitive: false,
    };
    let purge_job = record_photo_write(
        &mut tx,
        actor,
        &item,
        format!("Changed a photo caption in album {}", item.title),
        vec![change],
    )
    .await?;
    tx.commit().await.context("committing the caption")?;
    Ok(Outcome::Changed {
        value: (),
        purge_job,
    })
}

/// Take one photo out of an Album; the asset itself stays in the library.
///
/// # Errors
/// 404 `content_not_found` or `album_photo_not_found`; 403
/// `content_not_editable`; 422 `album_empty` when the photo is the last ready
/// one of a Published Album.
pub async fn remove_photo(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    asset: Uuid,
) -> Result<Outcome<()>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_for_photos(&mut tx, actor, id).await?;
    let removed = sqlx::query!(
        "DELETE FROM album_photos WHERE album_id = $1 AND asset_id = $2",
        id.0,
        asset
    )
    .execute(&mut *tx)
    .await
    .context("removing the photo")?
    .rows_affected();
    if removed == 0 {
        return Err(ApiError::NotFound("album_photo_not_found"));
    }
    let left = sqlx::query_scalar!(
        r#"SELECT count(*) AS "left!" FROM album_photos WHERE album_id = $1"#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("counting the photos")?;
    let left = usize::try_from(left).context("photo count")?;
    if item.status == ContentStatus::Published {
        publish_check(&mut tx, id).await?;
    }
    let purge_job = record_photo_write(
        &mut tx,
        actor,
        &item,
        format!("Removed a photo from album {}", item.title),
        vec![count_change(left + 1, left)],
    )
    .await?;
    tx.commit().await.context("committing the removal")?;
    Ok(Outcome::Changed {
        value: (),
        purge_job,
    })
}

/// Put the photos of an Album in the submitted order. Records one Update on
/// the Album ("Album photos reordered") and purges while it is Published.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the assets of its photos; 404
/// `content_not_found`; 403 `content_not_editable`.
pub async fn reorder_photos(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: &PhotoOrder,
) -> Result<Outcome<()>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_for_photos(&mut tx, actor, id).await?;
    let current = sqlx::query_scalar!(
        "SELECT asset_id FROM album_photos WHERE album_id = $1 ORDER BY position, asset_id",
        id.0
    )
    .fetch_all(&mut *tx)
    .await
    .context("reading the album photos")?;
    ordering::check_order(&input.ids, &current)?;
    if input.ids == current {
        return writes::unchanged(tx, ()).await;
    }
    let numbers: Vec<i32> = (0..).take(input.ids.len()).collect();
    sqlx::query!(
        "UPDATE album_photos SET position = t.position
         FROM unnest($2::uuid[], $3::int[]) AS t(asset_id, position)
         WHERE album_photos.album_id = $1 AND album_photos.asset_id = t.asset_id",
        id.0,
        &input.ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the photos")?;
    let purge_job = record_photo_write(
        &mut tx,
        actor,
        &item,
        "Album photos reordered".to_owned(),
        Vec::new(),
    )
    .await?;
    tx.commit().await.context("committing the order")?;
    Ok(Outcome::Changed {
        value: (),
        purge_job,
    })
}

/// What an Album needs before it may be published.
///
/// # Errors
/// 422 `album_empty` without a ready photo.
pub async fn publish_check(conn: &mut PgConnection, id: ContentId) -> Result<(), ApiError> {
    let ready = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM album_photos p
               JOIN media_assets m ON m.id = p.asset_id
               WHERE p.album_id = $1 AND m.kind = 'image' AND m.status = 'ready'
           ) AS "ready!""#,
        id.0
    )
    .fetch_one(conn)
    .await
    .context("checking the album photos")?;
    if ready {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("album_empty"))
    }
}

/// A page of Published Albums, newest first publication first. The route
/// checks for the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(db: &PgPool, page: i64) -> Result<PublicAlbumPage, ApiError> {
    let offset = (page - 1).saturating_mul(PUBLIC_PAGE);
    let rows = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, a.held_on,
                  (SELECT count(*) FROM album_photos p
                   JOIN media_assets m ON m.id = p.asset_id
                   WHERE p.album_id = c.id AND m.kind = 'image' AND m.status = 'ready')
                      AS "photo_count!",
                  (SELECT p.asset_id FROM album_photos p
                   JOIN media_assets m ON m.id = p.asset_id
                   WHERE p.album_id = c.id AND m.kind = 'image' AND m.status = 'ready'
                   ORDER BY p.position, p.asset_id LIMIT 1) AS cover_asset_id
           FROM content_items c
           JOIN albums a ON a.item_id = c.id
           WHERE c.kind = 'album' AND c.status = 'published'
           ORDER BY c.first_published_at DESC, c.id DESC
           LIMIT $1 OFFSET $2"#,
        PUBLIC_PAGE,
        offset,
    )
    .fetch_all(db)
    .await
    .context("listing public albums")?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!" FROM content_items
           WHERE kind = 'album' AND status = 'published'"#
    )
    .fetch_one(db)
    .await
    .context("counting public albums")?;
    let covers: Vec<Uuid> = rows.iter().filter_map(|row| row.cover_asset_id).collect();
    let covers = media::refs(db, &covers).await?;
    let items = rows
        .into_iter()
        .map(|row| PublicAlbumSummary {
            slug: row.slug,
            title: row.title,
            held_on: row.held_on,
            cover: row.cover_asset_id.and_then(|id| covers.get(&id).cloned()),
            photo_count: row.photo_count,
        })
        .collect();
    Ok(PublicAlbumPage { items, total })
}

/// The Album at `slug`, or where an old Slug moved to. The route checks for
/// the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// 404 `not_found` when no Published Album has or had the Slug.
pub async fn public_detail(db: &PgPool, slug: &str) -> Result<PublicAlbumLookup, ApiError> {
    match slug::resolve(db, KIND, slug).await? {
        None => Err(ApiError::NotFound("not_found")),
        Some(slug::Resolved::Moved { slug }) => Ok(PublicAlbumLookup::Moved { slug }),
        Some(slug::Resolved::Current(id)) => Ok(PublicAlbumLookup::Found {
            item: Box::new(public_album(db, id).await?),
        }),
    }
}

/// A Published Album by id with its ready photos, read in one query that
/// checks the status again: an Album unpublished or deleted after its Slug
/// resolved is 404.
///
/// # Errors
/// 404 `not_found` unless `id` is a Published Album.
pub async fn public_album(db: &PgPool, id: ContentId) -> Result<PublicAlbum, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, a.description, a.held_on,
                  m.id AS "asset_id?", p.caption AS "caption?"
           FROM content_items c
           JOIN albums a ON a.item_id = c.id
           LEFT JOIN album_photos p ON p.album_id = c.id
           LEFT JOIN media_assets m ON m.id = p.asset_id
                                   AND m.kind = 'image' AND m.status = 'ready'
           WHERE c.id = $1 AND c.kind = 'album' AND c.status = 'published'
           ORDER BY p.position, p.asset_id"#,
        id.0
    )
    .fetch_all(db)
    .await
    .context("reading the public album")?;
    let head = rows.first().ok_or(ApiError::NotFound("not_found"))?;
    let assets: Vec<Uuid> = rows.iter().filter_map(|row| row.asset_id).collect();
    let refs = media::refs(db, &assets).await?;
    let photos = rows
        .iter()
        .filter_map(|row| {
            let photo = refs.get(&row.asset_id?)?.clone();
            Some(PublicPhoto {
                photo,
                caption: row.caption.clone(),
            })
        })
        .collect();
    Ok(PublicAlbum {
        slug: head.slug.clone(),
        title: head.title.clone(),
        description: head.description.clone(),
        held_on: head.held_on,
        photos,
    })
}

/// A slide of the sign-in carousel: the first ready photo of a Published
/// Album, captioned with the Album's title.
#[derive(Debug, Serialize, ToSchema)]
pub struct SignInPhoto {
    pub photo: MediaRef,
    pub caption: String,
}

/// The first ready photo of each of the most recently published Albums, at
/// most [`SIGN_IN_PHOTOS`]. The route checks for the Village first
/// ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn sign_in_photos(db: &PgPool) -> Result<Vec<SignInPhoto>, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT c.title, cover.asset_id AS "asset_id!"
           FROM content_items c
           JOIN albums a ON a.item_id = c.id
           JOIN LATERAL (
               SELECT p.asset_id FROM album_photos p
               JOIN media_assets m ON m.id = p.asset_id
               WHERE p.album_id = c.id AND m.kind = 'image' AND m.status = 'ready'
               ORDER BY p.position, p.asset_id LIMIT 1
           ) cover ON true
           WHERE c.kind = 'album' AND c.status = 'published'
           ORDER BY c.first_published_at DESC, c.id DESC
           LIMIT $1"#,
        SIGN_IN_PHOTOS,
    )
    .fetch_all(db)
    .await
    .context("reading the sign-in photos")?;
    let assets: Vec<Uuid> = rows.iter().map(|row| row.asset_id).collect();
    let refs = media::refs(db, &assets).await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            Some(SignInPhoto {
                photo: refs.get(&row.asset_id)?.clone(),
                caption: row.title,
            })
        })
        .collect())
}
