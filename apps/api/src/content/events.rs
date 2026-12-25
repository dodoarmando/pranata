//! Events: village agenda entries with a place, a start and an end, a rich
//! text body, a Category (D-28) and an optional cover photo. An Event can be
//! cancelled and stays listed, marked as cancelled (D-26).

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    CategoryRef, ContentAuthor, ContentKind, ContentStatus, LockedItem, lock_item,
    news::cover_ref,
    optional_text, search_text, slug, validated_body, validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    categories,
    ids::{CategoryId, ContentId, UserId},
    media::{self, MediaRef},
    rich_text::{self, RichTextDoc},
    writes::{self, Outcome, enqueue_purge, invalid},
};

const KIND: ContentKind = ContentKind::Event;
const LOCATION_MAX: usize = 150;
const NOTE_MAX: usize = 200;
/// Events per public page.
pub const PUBLIC_PAGE: i64 = 9;

/// Which side of now an Event lies on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// Not over yet: `ends_at >= now`, so one running now counts.
    Upcoming,
    /// Over: `ends_at < now`.
    Past,
}

impl When {
    /// The snake case text of the `when` filter.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Upcoming => "upcoming",
            Self::Past => "past",
        }
    }

    /// The value stored as `text`, or `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Upcoming, Self::Past]
            .into_iter()
            .find(|when| when.as_str() == text)
    }
}

/// An Event as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Event {
    pub id: ContentId,
    pub title: String,
    /// The sanitized `ProseMirror` document.
    #[schema(value_type = Object)]
    pub body: Value,
    pub category: CategoryRef,
    /// Reported while the image is still processing too, with no variants yet.
    pub cover: Option<MediaRef>,
    pub location: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
    pub cancelled: bool,
    /// Why it is cancelled; `null` when it is not, or no reason was given.
    pub cancellation_note: Option<String>,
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

/// A new Event, saved as a Draft by its author.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewEvent {
    /// Trimmed, 1 to 150 characters.
    pub title: String,
    /// A `ProseMirror` document; sanitized against the allowlist.
    #[schema(value_type = Object)]
    pub body: Value,
    /// `null` for the built-in Category.
    pub category_id: Option<CategoryId>,
    /// An image asset, or `null` for none.
    pub cover_asset_id: Option<Uuid>,
    /// Trimmed, 1 to 150 characters.
    pub location: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub starts_at: OffsetDateTime,
    /// After `starts_at`.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
}

/// Every field of an Event, as its editor saves it. The nullable fields are
/// required too: `null` clears one, a missing key is a 422 (`required`), so a
/// partial body never resets a field. Saving keeps a cancellation.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EventUpdate {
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
    pub location: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The reason an Event is cancelled, and the version being cancelled.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EventCancellation {
    /// At most 200 characters; empty or `null` for none.
    pub note: Option<String>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// A Published Event in a public list; cancelled ones stay (D-26).
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicEventSummary {
    pub slug: String,
    pub title: String,
    pub location: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
    pub category: CategoryRef,
    /// `null` until the cover photo is processed.
    pub cover: Option<MediaRef>,
    pub cancelled: bool,
}

/// One public page of Events.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicEventPage {
    pub items: Vec<PublicEventSummary>,
    pub total: i64,
}

/// A Published Event on its own page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicEvent {
    pub slug: String,
    pub title: String,
    /// The body rendered by the server (D-17).
    pub html: String,
    pub location: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub starts_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
    pub category: CategoryRef,
    pub cover: Option<MediaRef>,
    pub cancelled: bool,
    pub cancellation_note: Option<String>,
    /// When it was first published.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a public address of an Event leads to: the Event, or its current Slug
/// when the address is an old one (D-25).
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PublicEventLookup {
    Found { item: Box<PublicEvent> },
    Moved { slug: String },
}

/// The validated fields of a write.
struct Fields {
    title: String,
    body: RichTextDoc,
    category: CategoryRef,
    cover_asset_id: Option<Uuid>,
    location: String,
    starts_at: OffsetDateTime,
    ends_at: OffsetDateTime,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    body: &'a Value,
    category_id: Uuid,
    cover_asset_id: Option<Uuid>,
    location: &'a str,
    starts_at: String,
    ends_at: String,
}

/// An instant as the database keeps it: UTC, to the microsecond.
fn stored(at: OffsetDateTime) -> OffsetDateTime {
    let at = at.to_offset(UtcOffset::UTC);
    at.replace_nanosecond(at.nanosecond() / 1000 * 1000)
        .unwrap_or(at)
}

fn stamp(at: OffsetDateTime) -> String {
    stored(at).format(&Rfc3339).unwrap_or_default()
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            body: self.body.as_value(),
            category_id: self.category.id.0,
            cover_asset_id: self.cover_asset_id,
            location: &self.location,
            starts_at: stamp(self.starts_at),
            ends_at: stamp(self.ends_at),
        }
    }

    fn search_text(&self) -> String {
        item_search_text(&self.title, &self.body, &self.location, &self.category.name)
    }
}

/// The text search finds an Event by.
fn item_search_text(
    title: &str,
    body: &RichTextDoc,
    location: &str,
    category_name: &str,
) -> String {
    search_text(&[title, &rich_text::plain_text(body), location, category_name])
}

/// Rewrite the search text of every Event in the Category, after it was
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
        "SELECT c.id, c.title, e.body, e.location
         FROM content_items c JOIN events e ON e.item_id = c.id
         WHERE e.category_id = $1
         ORDER BY c.id
         FOR UPDATE OF c",
        category.0,
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the events of a category")?;
    for row in rows {
        let body = rich_text::validate(&row.body).context("stored event body is invalid")?;
        sqlx::query!(
            "UPDATE content_items SET search_text = $2 WHERE id = $1",
            row.id,
            item_search_text(&row.title, &body, &row.location, name),
        )
        .execute(&mut *conn)
        .await
        .context("refreshing the search text of an event")?;
    }
    Ok(())
}

/// Check every field; the Category and the cover are looked up in the
/// caller's transaction, the Category locked against deletion.
#[allow(clippy::too_many_arguments)]
async fn validated(
    conn: &mut PgConnection,
    title: &str,
    body: &Value,
    category_id: Option<CategoryId>,
    cover_asset_id: Option<Uuid>,
    location: &str,
    starts_at: OffsetDateTime,
    ends_at: OffsetDateTime,
) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let body = validated_body(body, &mut errors);
    let location = location.trim().to_owned();
    if !(1..=LOCATION_MAX).contains(&location.chars().count()) {
        errors.push(invalid("location", "location_length"));
    }
    let (starts_at, ends_at) = (stored(starts_at), stored(ends_at));
    if ends_at <= starts_at {
        errors.push(invalid("ends_at", "range_invalid"));
    }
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
            location,
            starts_at,
            ends_at,
        }),
        _ => Err(ApiError::Validation(errors)),
    }
}

/// An Event as `actor` sees it in the editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<Event, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.slug, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  e.body, e.category_id AS "category_id: CategoryId", cat.name AS category_name,
                  e.cover_asset_id, e.location, e.starts_at, e.ends_at,
                  e.cancelled_at IS NOT NULL AS "cancelled!", e.cancellation_note
           FROM content_items c
           JOIN events e ON e.item_id = c.id
           JOIN users u ON u.id = c.author_id
           JOIN categories cat ON cat.id = e.category_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the event")?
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
    Ok(Event {
        id,
        title: row.title,
        body: row.body,
        category: CategoryRef {
            id: row.category_id,
            name: row.category_name,
        },
        cover,
        location: row.location,
        starts_at: row.starts_at,
        ends_at: row.ends_at,
        cancelled: row.cancelled,
        cancellation_note: row.cancellation_note,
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

/// An Event for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(db: &PgPool, actor: &Actor, id: ContentId) -> Result<Event, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id).await
}

/// Save a new Event as a Draft by `actor`. Nothing public changes, so nothing
/// is purged.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field `body`,
/// codes `body_invalid`, `body_too_large`; field `location`, code
/// `location_length`; field `ends_at`, code `range_invalid`; field
/// `category_id`, code `category_not_found`; field `cover_asset_id`, code
/// `photo_not_image`).
pub async fn create(db: &PgPool, actor: &Actor, input: NewEvent) -> Result<Event, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.body,
        input.category_id,
        input.cover_asset_id,
        &input.location,
        input.starts_at,
        input.ends_at,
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
        "INSERT INTO events (item_id, category_id, body, cover_asset_id, location, starts_at, ends_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
        id.0,
        fields.category.id.0,
        fields.body.as_value(),
        fields.cover_asset_id,
        fields.location,
        fields.starts_at,
        fields.ends_at,
    )
    .execute(&mut *tx)
    .await
    .context("saving the event")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Created event {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the event")?;
    Ok(created)
}

/// A full replacement names the Category and the cover, even as `null`.
fn require_keys(input: &EventUpdate) -> Result<(), ApiError> {
    let missing: Vec<_> = [
        ("category_id", input.category_id.is_some()),
        ("cover_asset_id", input.cover_asset_id.is_some()),
    ]
    .into_iter()
    .filter(|(_, present)| !present)
    .map(|(field, _)| invalid(field, "required"))
    .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Validation(missing))
    }
}

/// Replace every field of an Event; a cancellation stays. The edit rule is
/// checked under the row lock before the stale check. Purges only while the
/// Event is Published.
///
/// # Errors
/// 422 as for [`create`], and `required` for a missing `category_id` or
/// `cover_asset_id`; while the Event is Published also 422 `cover_not_ready`;
/// 404 `content_not_found`; 403 `content_not_editable`; 409 `stale_write`.
pub async fn update(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: EventUpdate,
) -> Result<Outcome<Event>, ApiError> {
    require_keys(&input)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.body,
        input.category_id.flatten(),
        input.cover_asset_id.flatten(),
        &input.location,
        input.starts_at,
        input.ends_at,
    )
    .await?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        "SELECT body, category_id, cover_asset_id, location, starts_at, ends_at
         FROM events WHERE item_id = $1",
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the event")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            body: &before.body,
            category_id: before.category_id,
            cover_asset_id: before.cover_asset_id,
            location: &before.location,
            starts_at: stamp(before.starts_at),
            ends_at: stamp(before.ends_at),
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
        "UPDATE events
         SET category_id = $2, body = $3, cover_asset_id = $4, location = $5,
             starts_at = $6, ends_at = $7
         WHERE item_id = $1",
        id.0,
        fields.category.id.0,
        fields.body.as_value(),
        fields.cover_asset_id,
        fields.location,
        fields.starts_at,
        fields.ends_at,
    )
    .execute(&mut *tx)
    .await
    .context("updating the event")?;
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
            summary: format!("Updated event {}", fields.title),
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
    tx.commit().await.context("committing the event")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// Cancel an Event (D-26): it stays listed, marked as cancelled. The edit rule
/// is checked under the row lock, then the Event's state, then the stale
/// check. Purges while the Event is Published.
///
/// # Errors
/// 422 `validation_failed` (field `note`, code `text_too_long`); 404
/// `content_not_found`; 403 `content_not_editable`; 409 `event_cancelled` or
/// `stale_write`.
pub async fn cancel(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: EventCancellation,
) -> Result<Outcome<Event>, ApiError> {
    let mut errors = Vec::new();
    let note = optional_text("note", input.note, NOTE_MAX, &mut errors);
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    if cancellation(&mut tx, id).await?.0 {
        return Err(ApiError::Conflict("event_cancelled"));
    }
    item.check_fresh(input.updated_at)?;
    sqlx::query!(
        "UPDATE events SET cancelled_at = clock_timestamp(), cancellation_note = $2
         WHERE item_id = $1",
        id.0,
        note,
    )
    .execute(&mut *tx)
    .await
    .context("cancelling the event")?;
    let changes = vec![
        FieldChange {
            field: "cancelled".to_owned(),
            before: Value::Bool(false),
            after: Value::Bool(true),
            sensitive: false,
        },
        FieldChange {
            field: "cancellation_note".to_owned(),
            before: Value::Null,
            after: note.map_or(Value::Null, Value::String),
            sensitive: false,
        },
    ];
    finish_cancellation(tx, actor, &item, "Event cancelled", changes).await
}

/// Take the cancellation back. Same order of checks as [`cancel`].
///
/// # Errors
/// 404 `content_not_found`; 403 `content_not_editable`; 409
/// `event_not_cancelled` or `stale_write`.
pub async fn reinstate(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    updated_at: OffsetDateTime,
) -> Result<Outcome<Event>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    let (cancelled, note) = cancellation(&mut tx, id).await?;
    if !cancelled {
        return Err(ApiError::Conflict("event_not_cancelled"));
    }
    item.check_fresh(updated_at)?;
    sqlx::query!(
        "UPDATE events SET cancelled_at = NULL, cancellation_note = NULL WHERE item_id = $1",
        id.0,
    )
    .execute(&mut *tx)
    .await
    .context("reinstating the event")?;
    let changes = vec![
        FieldChange {
            field: "cancelled".to_owned(),
            before: Value::Bool(true),
            after: Value::Bool(false),
            sensitive: false,
        },
        FieldChange {
            field: "cancellation_note".to_owned(),
            before: note.map_or(Value::Null, Value::String),
            after: Value::Null,
            sensitive: false,
        },
    ];
    finish_cancellation(tx, actor, &item, "Event reinstated", changes).await
}

/// Whether the Event is cancelled, and its note; read under the item's lock.
async fn cancellation(
    conn: &mut PgConnection,
    id: ContentId,
) -> Result<(bool, Option<String>), ApiError> {
    let row = sqlx::query!(
        r#"SELECT cancelled_at IS NOT NULL AS "cancelled!", cancellation_note
           FROM events WHERE item_id = $1"#,
        id.0
    )
    .fetch_one(conn)
    .await
    .context("reading the cancellation")?;
    Ok((row.cancelled, row.cancellation_note))
}

/// What cancelling and reinstating share after the change: touch the item,
/// audit it, purge while Published, answer with the Event.
async fn finish_cancellation(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    actor: &Actor,
    item: &LockedItem,
    summary: &str,
    changes: Vec<FieldChange>,
) -> Result<Outcome<Event>, ApiError> {
    sqlx::query!(
        "UPDATE content_items SET updated_at = clock_timestamp() WHERE id = $1",
        item.id.0
    )
    .execute(&mut *tx)
    .await
    .context("touching the content item")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: KIND.as_str(),
            object_id: item.id.0.to_string(),
            summary: summary.to_owned(),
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
    let value = detail(&mut tx, actor, item.id).await?;
    tx.commit().await.context("committing the cancellation")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// What an Event needs before it is published.
///
/// # Errors
/// 422 `cover_not_ready` while the cover is not a ready image.
pub async fn publish_check(conn: &mut PgConnection, id: ContentId) -> Result<(), ApiError> {
    let cover_ok = sqlx::query_scalar!(
        r#"SELECT e.cover_asset_id IS NULL OR (a.kind = 'image' AND a.status = 'ready')
                      AS "cover_ok!"
           FROM events e
           LEFT JOIN media_assets a ON a.id = e.cover_asset_id
           WHERE e.item_id = $1"#,
        id.0
    )
    .fetch_one(conn)
    .await
    .context("reading the event")?;
    if cover_ok {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("cover_not_ready"))
    }
}

/// A page of Published Events: upcoming ones by start, earliest first; past
/// ones latest start first. Cancelled ones stay (D-26). The route checks for
/// the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(
    db: &PgPool,
    when: When,
    category: Option<CategoryId>,
    page: i64,
    now: OffsetDateTime,
) -> Result<PublicEventPage, ApiError> {
    let offset = (page - 1).saturating_mul(PUBLIC_PAGE);
    let rows = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, e.location, e.starts_at, e.ends_at,
                  e.category_id AS "category_id: CategoryId", cat.name AS category_name,
                  e.cover_asset_id, e.cancelled_at IS NOT NULL AS "cancelled!"
           FROM content_items c
           JOIN events e ON e.item_id = c.id
           JOIN categories cat ON cat.id = e.category_id
           WHERE c.kind = 'event' AND c.status = 'published'
             AND ($1::uuid IS NULL OR e.category_id = $1)
             AND CASE $2::text WHEN 'upcoming' THEN e.ends_at >= $3 ELSE e.ends_at < $3 END
           ORDER BY CASE WHEN $2::text = 'upcoming' THEN e.starts_at END ASC,
                    CASE WHEN $2::text = 'past' THEN e.starts_at END DESC,
                    c.id
           LIMIT $4 OFFSET $5"#,
        category.map(|id| id.0),
        when.as_str(),
        now,
        PUBLIC_PAGE,
        offset,
    )
    .fetch_all(db)
    .await
    .context("listing public events")?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!"
           FROM content_items c JOIN events e ON e.item_id = c.id
           WHERE c.kind = 'event' AND c.status = 'published'
             AND ($1::uuid IS NULL OR e.category_id = $1)
             AND CASE $2::text WHEN 'upcoming' THEN e.ends_at >= $3 ELSE e.ends_at < $3 END"#,
        category.map(|id| id.0),
        when.as_str(),
        now,
    )
    .fetch_one(db)
    .await
    .context("counting public events")?;
    let covers: Vec<Uuid> = rows.iter().filter_map(|row| row.cover_asset_id).collect();
    let covers = media::refs(db, &covers).await?;
    let items = rows
        .into_iter()
        .map(|row| PublicEventSummary {
            slug: row.slug,
            title: row.title,
            location: row.location,
            starts_at: row.starts_at,
            ends_at: row.ends_at,
            category: CategoryRef {
                id: row.category_id,
                name: row.category_name,
            },
            cover: row.cover_asset_id.and_then(|id| covers.get(&id).cloned()),
            cancelled: row.cancelled,
        })
        .collect();
    Ok(PublicEventPage { items, total })
}

/// The published Event at `slug`, or where an old Slug moved to. Links to
/// `own_host` count as internal. The route checks for the Village first
/// ([`writes::ensure_village`]).
///
/// # Errors
/// 404 `not_found` when no Published Event has or had the Slug.
pub async fn public_detail(
    db: &PgPool,
    slug: &str,
    own_host: &str,
) -> Result<PublicEventLookup, ApiError> {
    match slug::resolve(db, KIND, slug).await? {
        None => Err(ApiError::NotFound("not_found")),
        Some(slug::Resolved::Moved { slug }) => Ok(PublicEventLookup::Moved { slug }),
        Some(slug::Resolved::Current(id)) => Ok(PublicEventLookup::Found {
            item: Box::new(public_event(db, id, own_host).await?),
        }),
    }
}

/// A Published Event by id, read in one query that checks the status again:
/// an item unpublished or deleted after its Slug resolved is 404.
///
/// # Errors
/// 404 `not_found` unless `id` is a Published Event.
pub async fn public_event(
    db: &PgPool,
    id: ContentId,
    own_host: &str,
) -> Result<PublicEvent, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, c.first_published_at AS "first_published_at!",
                  c.updated_at, e.body, e.category_id AS "category_id: CategoryId",
                  cat.name AS category_name, e.cover_asset_id, e.location,
                  e.starts_at, e.ends_at, e.cancelled_at IS NOT NULL AS "cancelled!",
                  e.cancellation_note
           FROM content_items c
           JOIN events e ON e.item_id = c.id
           JOIN categories cat ON cat.id = e.category_id
           WHERE c.id = $1 AND c.kind = 'event' AND c.status = 'published'"#,
        id.0
    )
    .fetch_optional(db)
    .await
    .context("reading the public event")?
    .ok_or(ApiError::NotFound("not_found"))?;
    let doc = rich_text::validate(&row.body).context("stored event body is invalid")?;
    let mut ids: HashSet<Uuid> = row.cover_asset_id.into_iter().collect();
    rich_text::image_ids(doc.as_value(), &mut ids);
    let ids: Vec<Uuid> = ids.into_iter().collect();
    let images: HashMap<Uuid, MediaRef> = media::refs(db, &ids).await?;
    let html = rich_text::to_html_for_site(&doc, own_host, &|id| images.get(&id).cloned());
    Ok(PublicEvent {
        slug: row.slug,
        title: row.title,
        html,
        location: row.location,
        starts_at: row.starts_at,
        ends_at: row.ends_at,
        category: CategoryRef {
            id: row.category_id,
            name: row.category_name,
        },
        cover: row.cover_asset_id.and_then(|id| images.get(&id).cloned()),
        cancelled: row.cancelled,
        cancellation_note: row.cancellation_note,
        published_at: row.first_published_at,
        updated_at: row.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_instants_match_the_database_precision() {
        let at = OffsetDateTime::parse("2026-12-03T22:00:00.123456789+07:00", &Rfc3339).unwrap();
        assert_eq!(stamp(at), "2026-12-03T15:00:00.123456Z");
    }

    #[test]
    fn when_round_trips() {
        for text in ["upcoming", "past"] {
            assert_eq!(When::parse(text).unwrap().as_str(), text);
        }
        assert!(When::parse("soon").is_none());
    }
}
