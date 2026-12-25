//! Announcements: short notices with a rich text body, shown on the public
//! site only from `starts_on` to `ends_on`, both days included, counted in the
//! Village's time zone (D-26). Becoming in effect or ending needs no write:
//! the public reads compare the dates with "today" on every call, and the HTML
//! cache's TTL (D-12) bounds how long a page stays out of date.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ContentAuthor, ContentKind, ContentStatus, excerpt, iso_date, lock_item, search_text, slug,
    validated_body, validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{ContentId, UserId},
    media::{self, MediaRef},
    region_codes::TimeZone,
    rich_text::{self, RichTextDoc},
    writes::{self, Outcome, enqueue_purge, invalid},
};

const KIND: ContentKind = ContentKind::Announcement;
const EXCERPT_MAX: usize = 200;

/// The date it is in the Village's time zone at `now`.
#[must_use]
pub fn today(zone: TimeZone, now: OffsetDateTime) -> Date {
    now.to_offset(zone.utc_offset()).date()
}

/// Where an Announcement's period lies relative to today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// Starts after today.
    Upcoming,
    /// `starts_on <= today <= ends_on`: shown while Published.
    Current,
    /// Ended before today.
    Ended,
}

impl Effect {
    /// The snake case text of the `effect` filter.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Upcoming => "upcoming",
            Self::Current => "current",
            Self::Ended => "ended",
        }
    }

    /// The effect stored as `text`, or `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Upcoming, Self::Current, Self::Ended]
            .into_iter()
            .find(|effect| effect.as_str() == text)
    }

    /// The effect of the period `starts_on` to `ends_on` on `today`.
    #[must_use]
    pub fn of(starts_on: Date, ends_on: Date, today: Date) -> Self {
        if today < starts_on {
            Self::Upcoming
        } else if today > ends_on {
            Self::Ended
        } else {
            Self::Current
        }
    }
}

/// An Announcement as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Announcement {
    pub id: ContentId,
    pub title: String,
    /// The sanitized `ProseMirror` document.
    #[schema(value_type = Object)]
    pub body: Value,
    /// First day it is shown.
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
    /// Last day it is shown.
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub ends_on: Date,
    /// Where the period lies relative to today in the Village's time zone.
    pub effect: Effect,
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

/// A new Announcement, saved as a Draft by its author.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewAnnouncement {
    /// Trimmed, 1 to 150 characters.
    pub title: String,
    /// A `ProseMirror` document; sanitized against the allowlist.
    #[schema(value_type = Object)]
    pub body: Value,
    /// `YYYY-MM-DD`, in the Village's time zone; may lie in the past.
    pub starts_on: String,
    /// `YYYY-MM-DD`, not before `starts_on`.
    pub ends_on: String,
}

/// Every field of an Announcement, as its editor saves it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AnnouncementUpdate {
    pub title: String,
    #[schema(value_type = Object)]
    pub body: Value,
    pub starts_on: String,
    pub ends_on: String,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// An Announcement in effect, in the public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicAnnouncementSummary {
    pub slug: String,
    pub title: String,
    /// The start of the body's text, at most 200 characters.
    pub excerpt: String,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub ends_on: Date,
}

/// An Announcement in effect, on its own page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicAnnouncement {
    pub slug: String,
    pub title: String,
    /// The body rendered by the server (D-17).
    pub html: String,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub ends_on: Date,
    /// When it was first published.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a public address of an Announcement leads to: the Announcement, or
/// its current Slug when the address is an old one (D-25).
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PublicAnnouncementLookup {
    Found { item: Box<PublicAnnouncement> },
    Moved { slug: String },
}

/// The validated fields of a write.
struct Fields {
    title: String,
    body: RichTextDoc,
    starts_on: Date,
    ends_on: Date,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    body: &'a Value,
    starts_on: String,
    ends_on: String,
}

fn iso(date: Date) -> String {
    date.format(&Iso8601::DATE).unwrap_or_default()
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            body: self.body.as_value(),
            starts_on: iso(self.starts_on),
            ends_on: iso(self.ends_on),
        }
    }

    fn search_text(&self) -> String {
        search_text(&[&self.title, &rich_text::plain_text(&self.body)])
    }
}

fn parse_date(field: &str, text: &str, errors: &mut Vec<FieldError>) -> Option<Date> {
    let date = Date::parse(text.trim(), &Iso8601::DATE).ok();
    if date.is_none() {
        errors.push(invalid(field, "invalid"));
    }
    date
}

fn validated(
    title: &str,
    body: &Value,
    starts_on: &str,
    ends_on: &str,
) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let body = validated_body(body, &mut errors);
    let starts_on = parse_date("starts_on", starts_on, &mut errors);
    let ends_on = parse_date("ends_on", ends_on, &mut errors);
    if let (Some(starts_on), Some(ends_on)) = (starts_on, ends_on)
        && ends_on < starts_on
    {
        errors.push(invalid("ends_on", "range_invalid"));
    }
    match (body, starts_on, ends_on) {
        (Some(body), Some(starts_on), Some(ends_on)) if errors.is_empty() => Ok(Fields {
            title,
            body,
            starts_on,
            ends_on,
        }),
        _ => Err(ApiError::Validation(errors)),
    }
}

/// An Announcement as `actor` sees it in the editor; `today` is the date in
/// the Village's time zone.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
    today: Date,
) -> Result<Announcement, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.slug, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  a.body, a.starts_on, a.ends_on
           FROM content_items c
           JOIN announcements a ON a.item_id = c.id
           JOIN users u ON u.id = c.author_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("reading the announcement")?
    .ok_or(ApiError::NotFound("content_not_found"))?;
    let status = ContentStatus::parse(&row.status)
        .with_context(|| format!("unknown stored content status {}", row.status))?;
    let state = ItemState {
        author: row.author_id,
        status,
    };
    Ok(Announcement {
        id,
        title: row.title,
        body: row.body,
        starts_on: row.starts_on,
        ends_on: row.ends_on,
        effect: Effect::of(row.starts_on, row.ends_on, today),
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

/// An Announcement for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    today: Date,
) -> Result<Announcement, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id, today).await
}

/// Save a new Announcement as a Draft by `actor`. Nothing public changes, so
/// nothing is purged.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field `body`,
/// codes `body_invalid`, `body_too_large`; fields `starts_on`, `ends_on`, code
/// `invalid`; field `ends_on`, code `range_invalid`).
pub async fn create(
    db: &PgPool,
    actor: &Actor,
    input: NewAnnouncement,
    today: Date,
) -> Result<Announcement, ApiError> {
    let fields = validated(&input.title, &input.body, &input.starts_on, &input.ends_on)?;
    let mut tx = db.begin().await.context("starting transaction")?;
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
        "INSERT INTO announcements (item_id, body, starts_on, ends_on) VALUES ($1, $2, $3, $4)",
        id.0,
        fields.body.as_value(),
        fields.starts_on,
        fields.ends_on,
    )
    .execute(&mut *tx)
    .await
    .context("saving the announcement")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Created announcement {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id, today).await?;
    tx.commit().await.context("committing the announcement")?;
    Ok(created)
}

/// Replace every field of an Announcement. The edit rule is checked under the
/// row lock before the stale check. Purges only while it is Published.
///
/// # Errors
/// 422 as for [`create`]; 404 `content_not_found`; 403 `content_not_editable`;
/// 409 `stale_write`.
pub async fn update(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: AnnouncementUpdate,
    today: Date,
) -> Result<Outcome<Announcement>, ApiError> {
    let fields = validated(&input.title, &input.body, &input.starts_on, &input.ends_on)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        "SELECT body, starts_on, ends_on FROM announcements WHERE item_id = $1",
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the announcement")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            body: &before.body,
            starts_on: iso(before.starts_on),
            ends_on: iso(before.ends_on),
        },
        &fields.tracked(),
    );
    if changes.is_empty() {
        let value = detail(&mut tx, actor, id, today).await?;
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
        "UPDATE announcements SET body = $2, starts_on = $3, ends_on = $4 WHERE item_id = $1",
        id.0,
        fields.body.as_value(),
        fields.starts_on,
        fields.ends_on,
    )
    .execute(&mut *tx)
    .await
    .context("updating the announcement")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Updated announcement {}", fields.title),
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
    let value = detail(&mut tx, actor, id, today).await?;
    tx.commit().await.context("committing the announcement")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// The Announcements in effect on `today`, the newest start first (the first
/// is the home page bar's). The route checks for the Village first
/// ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(
    db: &PgPool,
    today: Date,
) -> Result<Vec<PublicAnnouncementSummary>, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, a.body, a.starts_on, a.ends_on
           FROM content_items c
           JOIN announcements a ON a.item_id = c.id
           WHERE c.kind = 'announcement' AND c.status = 'published'
             AND a.starts_on <= $1 AND a.ends_on >= $1
           ORDER BY a.starts_on DESC, c.first_published_at DESC, c.id DESC"#,
        today,
    )
    .fetch_all(db)
    .await
    .context("listing public announcements")?;
    rows.into_iter()
        .map(|row| {
            let doc =
                rich_text::validate(&row.body).context("stored announcement body is invalid")?;
            Ok(PublicAnnouncementSummary {
                slug: row.slug,
                title: row.title,
                excerpt: excerpt(&rich_text::plain_text(&doc), EXCERPT_MAX),
                starts_on: row.starts_on,
                ends_on: row.ends_on,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()
        .map_err(ApiError::from)
}

/// The Announcement at `slug` while it is in effect on `today`, or where an
/// old Slug moved to while the Announcement there is in effect. Links to `own_host` count as internal. The route checks
/// for the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// 404 `not_found` when no Published Announcement has or had the Slug, or the
/// one that has it is outside its period (also for an old Slug).
pub async fn public_detail(
    db: &PgPool,
    slug: &str,
    own_host: &str,
    today: Date,
) -> Result<PublicAnnouncementLookup, ApiError> {
    match slug::resolve(db, KIND, slug).await? {
        None => Err(ApiError::NotFound("not_found")),
        Some(slug::Resolved::Moved { slug }) => {
            // A redirect to an Announcement that is not in effect would lead
            // to a 404, so the old address answers 404 itself.
            let in_effect = sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM content_items c
                       JOIN announcements a ON a.item_id = c.id
                       WHERE c.kind = 'announcement' AND c.slug = $1
                         AND c.status = 'published'
                         AND a.starts_on <= $2 AND a.ends_on >= $2
                   ) AS "in_effect!""#,
                slug,
                today,
            )
            .fetch_one(db)
            .await
            .context("checking the moved announcement")?;
            if in_effect {
                Ok(PublicAnnouncementLookup::Moved { slug })
            } else {
                Err(ApiError::NotFound("not_found"))
            }
        }
        Some(slug::Resolved::Current(id)) => Ok(PublicAnnouncementLookup::Found {
            item: Box::new(public_announcement(db, id, own_host, today).await?),
        }),
    }
}

/// A Published Announcement in effect on `today`, by id, read in one query
/// that checks the status and the period again: an item unpublished or
/// deleted after its Slug resolved is 404.
///
/// # Errors
/// 404 `not_found` unless `id` is a Published Announcement in effect.
pub async fn public_announcement(
    db: &PgPool,
    id: ContentId,
    own_host: &str,
    today: Date,
) -> Result<PublicAnnouncement, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, c.first_published_at AS "first_published_at!",
                  c.updated_at, a.body, a.starts_on, a.ends_on
           FROM content_items c
           JOIN announcements a ON a.item_id = c.id
           WHERE c.id = $1 AND c.kind = 'announcement' AND c.status = 'published'
             AND a.starts_on <= $2 AND a.ends_on >= $2"#,
        id.0,
        today,
    )
    .fetch_optional(db)
    .await
    .context("reading the public announcement")?
    .ok_or(ApiError::NotFound("not_found"))?;
    let doc = rich_text::validate(&row.body).context("stored announcement body is invalid")?;
    let mut ids: HashSet<Uuid> = HashSet::new();
    rich_text::image_ids(doc.as_value(), &mut ids);
    let ids: Vec<Uuid> = ids.into_iter().collect();
    let images: HashMap<Uuid, MediaRef> = media::refs(db, &ids).await?;
    let html = rich_text::to_html_for_site(&doc, own_host, &|id| images.get(&id).cloned());
    Ok(PublicAnnouncement {
        slug: row.slug,
        title: row.title,
        html,
        starts_on: row.starts_on,
        ends_on: row.ends_on,
        published_at: row.first_published_at,
        updated_at: row.updated_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::{Month, format_description::well_known::Rfc3339};

    fn day(day: u8) -> Date {
        Date::from_calendar_date(2026, Month::December, day).unwrap()
    }

    #[test]
    fn today_follows_the_village_zone() {
        let now = OffsetDateTime::parse("2026-12-03T15:00:00Z", &Rfc3339).unwrap();
        assert_eq!(today(TimeZone::Wib, now), day(3));
        assert_eq!(today(TimeZone::Wit, now), day(4));
    }

    #[test]
    fn effect_is_inclusive_at_both_ends() {
        assert_eq!(Effect::of(day(2), day(4), day(1)), Effect::Upcoming);
        assert_eq!(Effect::of(day(2), day(4), day(2)), Effect::Current);
        assert_eq!(Effect::of(day(2), day(4), day(4)), Effect::Current);
        assert_eq!(Effect::of(day(2), day(4), day(5)), Effect::Ended);
    }
}
