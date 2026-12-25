//! News Posts: dated stories, each in one Category (D-28), with a rich text
//! body (D-17) and an optional cover photo. The first workflow kind; the shared
//! rules live in [`crate::content`].

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    CategoryRef, ContentAuthor, ContentKind, ContentStatus, body_is_empty, excerpt, lock_item,
    optional_text, search_text, slug, validated_body, validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    categories,
    ids::{CategoryId, ContentId, UserId},
    media::{self, MediaRef, MediaVariant},
    rich_text::{self, RichTextDoc},
    writes::{self, Outcome, enqueue_purge, invalid},
};

const KIND: ContentKind = ContentKind::NewsPost;
const CAPTION_MAX: usize = 200;
const EXCERPT_MAX: usize = 160;
/// News Posts per public page.
pub const PUBLIC_PAGE: i64 = 9;

/// A News Post as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct NewsPost {
    pub id: ContentId,
    pub title: String,
    /// The sanitized `ProseMirror` document.
    #[schema(value_type = Object)]
    pub body: Value,
    pub category: CategoryRef,
    /// Reported while the image is still processing too, with no variants yet.
    pub cover: Option<MediaRef>,
    pub cover_caption: Option<String>,
    pub status: ContentStatus,
    pub slug: Option<String>,
    pub author: ContentAuthor,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub first_published_at: Option<OffsetDateTime>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// Whether the signed-in User may edit it (D-23).
    pub can_edit: bool,
}

/// A new News Post, saved as a Draft by its author.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewNewsPost {
    /// Trimmed, 1 to 150 characters.
    pub title: String,
    /// A `ProseMirror` document; sanitized against the allowlist.
    #[schema(value_type = Object)]
    pub body: Value,
    /// `null` for the built-in Category.
    pub category_id: Option<CategoryId>,
    /// An image asset, or `null` for none.
    pub cover_asset_id: Option<Uuid>,
    /// At most 200 characters, or `null` for none.
    pub cover_caption: Option<String>,
}

/// Every field of a News Post, as its editor saves it. The nullable fields
/// are required too: `null` clears one, a missing key is a 422 (`required`),
/// so a partial body never resets a field.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewsPostUpdate {
    pub title: String,
    #[schema(value_type = Object)]
    pub body: Value,
    /// `null` for the built-in Category.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<CategoryId>, required = true)]
    pub category_id: Option<Option<CategoryId>>,
    /// An image asset, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<Uuid>, required = true)]
    pub cover_asset_id: Option<Option<Uuid>>,
    /// At most 200 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub cover_caption: Option<Option<String>>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// A published News Post in a public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicNewsSummary {
    pub slug: String,
    pub title: String,
    /// The start of the body's text, at most 160 characters.
    pub excerpt: String,
    pub category: CategoryRef,
    /// `null` until the cover photo is processed.
    pub cover: Option<MediaRef>,
    /// When it was first published.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
}

/// One public page of News Posts, newest first.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicNewsPage {
    pub items: Vec<PublicNewsSummary>,
    pub total: i64,
}

/// A published News Post on its own page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicNewsPost {
    pub slug: String,
    pub title: String,
    /// The body rendered by the server (D-17).
    pub html: String,
    pub category: CategoryRef,
    pub cover: Option<MediaRef>,
    pub cover_caption: Option<String>,
    /// When it was first published.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a public address of a News Post leads to: the post, or its current
/// Slug when the address is an old one (answered with a redirect, D-25).
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PublicNewsLookup {
    Found { item: Box<PublicNewsPost> },
    Moved { slug: String },
}

/// The validated fields of a write.
struct Fields {
    title: String,
    body: RichTextDoc,
    category: CategoryRef,
    cover_asset_id: Option<Uuid>,
    cover_caption: Option<String>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    body: &'a Value,
    category_id: Uuid,
    cover_asset_id: Option<Uuid>,
    cover_caption: Option<&'a str>,
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            body: self.body.as_value(),
            category_id: self.category.id.0,
            cover_asset_id: self.cover_asset_id,
            cover_caption: self.cover_caption.as_deref(),
        }
    }

    fn search_text(&self) -> String {
        item_search_text(&self.title, &self.body, &self.category.name)
    }
}

/// The text search finds a News Post by.
fn item_search_text(title: &str, body: &RichTextDoc, category_name: &str) -> String {
    search_text(&[title, &rich_text::plain_text(body), category_name])
}

/// Rewrite the search text of every News Post in the Category, after it was
/// renamed to `name`, in the caller's transaction. Leaves `updated_at` alone:
/// nothing an editor sees changed. The items are read `FOR UPDATE`, so a
/// concurrent edit finishes first and is never overwritten with stale text.
///
/// # Errors
/// Fails when reading or writing fails, or a stored body is invalid.
pub async fn refresh_category_search_text(
    conn: &mut PgConnection,
    category: CategoryId,
    name: &str,
) -> anyhow::Result<()> {
    let rows = sqlx::query!(
        "SELECT c.id, c.title, n.body
         FROM content_items c JOIN news_posts n ON n.item_id = c.id
         WHERE n.category_id = $1
         ORDER BY c.id
         FOR UPDATE OF c",
        category.0,
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the news posts of a category")?;
    for row in rows {
        let body = rich_text::validate(&row.body).context("stored news post body is invalid")?;
        sqlx::query!(
            "UPDATE content_items SET search_text = $2 WHERE id = $1",
            row.id,
            item_search_text(&row.title, &body, name),
        )
        .execute(&mut *conn)
        .await
        .context("refreshing the search text of a news post")?;
    }
    Ok(())
}

/// Check every field; the Category and the cover are looked up in the
/// caller's transaction, the Category locked against deletion.
async fn validated(
    conn: &mut PgConnection,
    title: &str,
    body: &Value,
    category_id: Option<CategoryId>,
    cover_asset_id: Option<Uuid>,
    cover_caption: Option<String>,
) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let body = validated_body(body, &mut errors);
    let cover_caption = optional_text("cover_caption", cover_caption, CAPTION_MAX, &mut errors);
    let category_id = match category_id {
        Some(id) => id,
        None => categories::default_category(conn).await?,
    };
    let category = sqlx::query_scalar!(
        "SELECT name FROM categories WHERE id = $1 FOR KEY SHARE",
        category_id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the category")?
    .map(|name| CategoryRef {
        id: category_id,
        name,
    });
    if category.is_none() {
        errors.push(invalid("category_id", "category_not_found"));
    }
    if let Some(cover) = cover_asset_id {
        let is_image = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT 1 FROM media_assets WHERE id = $1 AND kind = 'image') AS "is_image!""#,
            cover
        )
        .fetch_one(&mut *conn)
        .await
        .context("checking the cover")?;
        if !is_image {
            errors.push(invalid("cover_asset_id", "photo_not_image"));
        }
    }
    match (body, category) {
        (Some(body), Some(category)) if errors.is_empty() => Ok(Fields {
            title,
            body,
            category,
            cover_asset_id,
            cover_caption,
        }),
        _ => Err(ApiError::Validation(errors)),
    }
}

/// The cover as the editor shows it: any image asset, with the variants it
/// has so far (none while pending).
pub(super) async fn cover_ref(conn: &mut PgConnection, id: Uuid) -> Result<MediaRef, ApiError> {
    let variants = sqlx::query!(
        "SELECT width, path FROM media_variants WHERE asset_id = $1 ORDER BY width",
        id
    )
    .fetch_all(conn)
    .await
    .context("reading the cover variants")?
    .into_iter()
    .map(|variant| MediaVariant {
        width: variant.width,
        url: media::variant_url(&variant.path),
    })
    .collect();
    Ok(MediaRef {
        id,
        alt: None,
        variants,
    })
}

/// A News Post as `actor` sees it in the editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<NewsPost, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.slug, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  n.body, n.category_id AS "category_id: CategoryId", cat.name AS category_name,
                  n.cover_asset_id, n.cover_caption
           FROM content_items c
           JOIN news_posts n ON n.item_id = c.id
           JOIN users u ON u.id = c.author_id
           JOIN categories cat ON cat.id = n.category_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the news post")?
    .ok_or(ApiError::NotFound("content_not_found"))?;
    let status = ContentStatus::parse(&row.status)
        .with_context(|| format!("unknown stored content status {}", row.status))?;
    let cover = match row.cover_asset_id {
        Some(cover) => Some(cover_ref(conn, cover).await?),
        None => None,
    };
    let state = ItemState {
        author: row.author_id,
        status,
    };
    Ok(NewsPost {
        id,
        title: row.title,
        body: row.body,
        category: CategoryRef {
            id: row.category_id,
            name: row.category_name,
        },
        cover,
        cover_caption: row.cover_caption,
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

/// A News Post for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(db: &PgPool, actor: &Actor, id: ContentId) -> Result<NewsPost, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id).await
}

/// Save a new News Post as a Draft by `actor`. Nothing public changes, so
/// nothing is purged.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field `body`,
/// codes `body_invalid`, `body_too_large`; field `category_id`, code
/// `category_not_found`; field `cover_asset_id`, code `photo_not_image`; field
/// `cover_caption`, code `text_too_long`).
pub async fn create(db: &PgPool, actor: &Actor, input: NewNewsPost) -> Result<NewsPost, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.body,
        input.category_id,
        input.cover_asset_id,
        input.cover_caption,
    )
    .await?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO content_items (kind, title, author_id, search_text)
           VALUES ($1, $2, $3, $4) RETURNING id AS "id: ContentId""#,
        KIND.as_str(),
        fields.title,
        actor.id.0,
        fields.search_text(),
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the content item")?;
    sqlx::query!(
        "INSERT INTO news_posts (item_id, category_id, body, cover_asset_id, cover_caption)
         VALUES ($1, $2, $3, $4, $5)",
        id.0,
        fields.category.id.0,
        fields.body.as_value(),
        fields.cover_asset_id,
        fields.cover_caption,
    )
    .execute(&mut *tx)
    .await
    .context("saving the news post")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Created news post {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the news post")?;
    Ok(created)
}

/// Replace every field of a News Post. The edit rule is checked under the row
/// lock before the stale check, so a writer's save after a publish is refused
/// (Review Focus 1). Purges only while the post is Published.
///
/// # Errors
/// 422 as for [`create`], and `required` for a missing `category_id`,
/// `cover_asset_id` or `cover_caption`; while the post is Published also the
/// publish rules: 422 `validation_failed` (field `body`, code `body_required`)
/// and 422 `cover_not_ready`; 404 `content_not_found`; 403
/// `content_not_editable`; 409 `stale_write`.
pub async fn update(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: NewsPostUpdate,
) -> Result<Outcome<NewsPost>, ApiError> {
    let mut missing = Vec::new();
    let mut given = |field: &str, present: bool| {
        if !present {
            missing.push(invalid(field, "required"));
        }
    };
    given("category_id", input.category_id.is_some());
    given("cover_asset_id", input.cover_asset_id.is_some());
    given("cover_caption", input.cover_caption.is_some());
    if !missing.is_empty() {
        return Err(ApiError::Validation(missing));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.body,
        input.category_id.flatten(),
        input.cover_asset_id.flatten(),
        input.cover_caption.flatten(),
    )
    .await?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        "SELECT body, category_id, cover_asset_id, cover_caption FROM news_posts WHERE item_id = $1",
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the news post")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            body: &before.body,
            category_id: before.category_id,
            cover_asset_id: before.cover_asset_id,
            cover_caption: before.cover_caption.as_deref(),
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
        fields.search_text(),
    )
    .execute(&mut *tx)
    .await
    .context("updating the content item")?;
    sqlx::query!(
        "UPDATE news_posts SET category_id = $2, body = $3, cover_asset_id = $4, cover_caption = $5
         WHERE item_id = $1",
        id.0,
        fields.category.id.0,
        fields.body.as_value(),
        fields.cover_asset_id,
        fields.cover_caption,
    )
    .execute(&mut *tx)
    .await
    .context("updating the news post")?;
    if item.status == ContentStatus::Published {
        publish_check(&mut tx, id).await?;
    }
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Updated news post {}", fields.title),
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
    tx.commit().await.context("committing the news post")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// What a News Post needs before it is published.
///
/// # Errors
/// 422 `validation_failed` (field `body`, code `body_required`) for a body
/// without text; 422 `cover_not_ready` while the cover is not a ready image.
pub async fn publish_check(conn: &mut PgConnection, id: ContentId) -> Result<(), ApiError> {
    let row = sqlx::query!(
        r#"SELECT n.body,
                  n.cover_asset_id IS NULL OR (a.kind = 'image' AND a.status = 'ready')
                      AS "cover_ok!"
           FROM news_posts n
           LEFT JOIN media_assets a ON a.id = n.cover_asset_id
           WHERE n.item_id = $1"#,
        id.0
    )
    .fetch_one(conn)
    .await
    .context("reading the news post")?;
    if body_is_empty(&row.body) {
        return Err(ApiError::Validation(vec![invalid("body", "body_required")]));
    }
    if !row.cover_ok {
        return Err(ApiError::Unprocessable("cover_not_ready"));
    }
    Ok(())
}

/// A page of published News Posts, newest first publication first. The
/// route checks for the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(
    db: &PgPool,
    category: Option<CategoryId>,
    page: i64,
) -> Result<PublicNewsPage, ApiError> {
    let offset = (page - 1).saturating_mul(PUBLIC_PAGE);
    let rows = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, c.first_published_at AS "first_published_at!",
                  n.body, n.category_id AS "category_id: CategoryId", cat.name AS category_name,
                  n.cover_asset_id
           FROM content_items c
           JOIN news_posts n ON n.item_id = c.id
           JOIN categories cat ON cat.id = n.category_id
           WHERE c.kind = 'news_post' AND c.status = 'published'
             AND ($1::uuid IS NULL OR n.category_id = $1)
           ORDER BY c.first_published_at DESC, c.id DESC
           LIMIT $2 OFFSET $3"#,
        category.map(|id| id.0),
        PUBLIC_PAGE,
        offset,
    )
    .fetch_all(db)
    .await
    .context("listing public news")?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!"
           FROM content_items c JOIN news_posts n ON n.item_id = c.id
           WHERE c.kind = 'news_post' AND c.status = 'published'
             AND ($1::uuid IS NULL OR n.category_id = $1)"#,
        category.map(|id| id.0),
    )
    .fetch_one(db)
    .await
    .context("counting public news")?;
    let covers: Vec<Uuid> = rows.iter().filter_map(|row| row.cover_asset_id).collect();
    let covers = media::refs(db, &covers).await?;
    let items = rows
        .into_iter()
        .map(|row| {
            let doc = rich_text::validate(&row.body).context("stored news body is invalid")?;
            Ok(PublicNewsSummary {
                slug: row.slug,
                title: row.title,
                excerpt: excerpt(&rich_text::plain_text(&doc), EXCERPT_MAX),
                category: CategoryRef {
                    id: row.category_id,
                    name: row.category_name,
                },
                cover: row.cover_asset_id.and_then(|id| covers.get(&id).cloned()),
                published_at: row.first_published_at,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(PublicNewsPage { items, total })
}

/// The published News Post at `slug`, or where an old Slug moved to. Links
/// to `own_host` count as internal. The route checks for the Village first
/// ([`writes::ensure_village`]).
///
/// # Errors
/// 404 `not_found` when no Published News Post has or had the Slug.
pub async fn public_detail(
    db: &PgPool,
    slug: &str,
    own_host: &str,
) -> Result<PublicNewsLookup, ApiError> {
    match slug::resolve(db, KIND, slug).await? {
        None => Err(ApiError::NotFound("not_found")),
        Some(slug::Resolved::Moved { slug }) => Ok(PublicNewsLookup::Moved { slug }),
        Some(slug::Resolved::Current(id)) => Ok(PublicNewsLookup::Found {
            item: Box::new(public_post(db, id, own_host).await?),
        }),
    }
}

/// A Published News Post by id, read in one query that checks the status
/// again: an item unpublished or deleted after its Slug resolved is 404.
///
/// # Errors
/// 404 `not_found` unless `id` is a Published News Post.
pub async fn public_post(
    db: &PgPool,
    id: ContentId,
    own_host: &str,
) -> Result<PublicNewsPost, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, c.first_published_at AS "first_published_at!",
                  c.updated_at, n.body, n.category_id AS "category_id: CategoryId",
                  cat.name AS category_name, n.cover_asset_id, n.cover_caption
           FROM content_items c
           JOIN news_posts n ON n.item_id = c.id
           JOIN categories cat ON cat.id = n.category_id
           WHERE c.id = $1 AND c.kind = 'news_post' AND c.status = 'published'"#,
        id.0
    )
    .fetch_optional(db)
    .await
    .context("reading the public news post")?
    .ok_or(ApiError::NotFound("not_found"))?;
    let doc = rich_text::validate(&row.body).context("stored news body is invalid")?;
    let mut ids: HashSet<Uuid> = row.cover_asset_id.into_iter().collect();
    rich_text::image_ids(doc.as_value(), &mut ids);
    let ids: Vec<Uuid> = ids.into_iter().collect();
    let images: HashMap<Uuid, MediaRef> = media::refs(db, &ids).await?;
    let html = rich_text::to_html_for_site(&doc, own_host, &|id| images.get(&id).cloned());
    Ok(PublicNewsPost {
        slug: row.slug,
        title: row.title,
        html,
        category: CategoryRef {
            id: row.category_id,
            name: row.category_name,
        },
        cover: row.cover_asset_id.and_then(|id| images.get(&id).cloned()),
        cover_caption: row.cover_caption,
        published_at: row.first_published_at,
        updated_at: row.updated_at,
    })
}
