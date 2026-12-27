//! Workflow content: the seven kinds that move Draft → Submitted → Published
//! (D-23). They share `content_items` (title, Slug, status, author,
//! timestamps, search text); each kind keeps its own fields in a detail table
//! keyed by the item id.

pub mod albums;
pub mod announcements;
pub mod contacts;
pub mod documents;
pub mod events;
pub mod news;
pub mod pages;
pub mod slug;
pub mod workflow;

use anyhow::Context;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, AppState, FieldError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{CategoryId, ContactCategoryId, ContentId, UserId},
    media::MediaRef,
    rich_text,
    writes::{self, Outcome, enqueue_purge, invalid},
};
use workflow::{Actor, DeleteNeeds, ItemState, Transition};

/// Longest title, after trimming.
pub const TITLE_MAX: usize = 150;
/// Items per page of an admin list.
pub const ADMIN_PAGE: i64 = 20;

/// The kinds of workflow content, snake case in JSON, in `content_items.kind`
/// and as the audit `object_type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContentKind {
    NewsPost,
    Announcement,
    Event,
    Page,
    Album,
    ImportantContact,
    TransparencyDocument,
}

impl ContentKind {
    /// The snake case text stored in `content_items.kind`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NewsPost => "news_post",
            Self::Announcement => "announcement",
            Self::Event => "event",
            Self::Page => "page",
            Self::Album => "album",
            Self::ImportantContact => "important_contact",
            Self::TransparencyDocument => "transparency_document",
        }
    }

    /// The kind stored as `text`, or `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::NewsPost,
            Self::Announcement,
            Self::Event,
            Self::Page,
            Self::Album,
            Self::ImportantContact,
            Self::TransparencyDocument,
        ]
        .into_iter()
        .find(|kind| kind.as_str() == text)
    }

    fn from_db(text: &str) -> anyhow::Result<Self> {
        Self::parse(text).ok_or_else(|| anyhow::anyhow!("unknown stored content kind {text}"))
    }

    /// How audit summaries name an item of this kind.
    #[must_use]
    pub const fn noun(self) -> &'static str {
        match self {
            Self::NewsPost => "news post",
            Self::Announcement => "announcement",
            Self::Event => "event",
            Self::Page => "page",
            Self::Album => "album",
            Self::ImportantContact => "important contact",
            Self::TransparencyDocument => "transparency document",
        }
    }

    /// The Slug used when a title has no letter or digit, for the kinds that
    /// have a detail page (D-25); `None` for the kinds without a Slug.
    #[must_use]
    pub const fn slug_fallback(self) -> Option<&'static str> {
        match self {
            Self::NewsPost => Some("berita"),
            Self::Announcement => Some("pengumuman"),
            Self::Event => Some("agenda"),
            Self::Page => Some("halaman"),
            Self::Album => Some("album"),
            Self::ImportantContact | Self::TransparencyDocument => None,
        }
    }

    /// Whether items of this kind get a Slug when first published.
    #[must_use]
    pub const fn is_slugged(self) -> bool {
        self.slug_fallback().is_some()
    }
}

/// Where an item is in the workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContentStatus {
    Draft,
    Submitted,
    Published,
}

impl ContentStatus {
    /// The snake case text stored in `content_items.status`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Submitted => "submitted",
            Self::Published => "published",
        }
    }

    /// The status stored as `text`, or `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Draft, Self::Submitted, Self::Published]
            .into_iter()
            .find(|status| status.as_str() == text)
    }

    fn from_db(text: &str) -> anyhow::Result<Self> {
        Self::parse(text).ok_or_else(|| anyhow::anyhow!("unknown stored content status {text}"))
    }
}

/// A Category as content refers to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct CategoryRef {
    pub id: CategoryId,
    pub name: String,
}

/// A Contact Category as content refers to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ContactCategoryRef {
    pub id: ContactCategoryId,
    pub name: String,
}

/// The label a row of an admin content list carries: each kind of item points
/// at one of two lists. On the wire both are `{id, name}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(untagged)]
pub enum ContentCategory {
    Category(CategoryRef),
    Contact(ContactCategoryRef),
}

impl ContentCategory {
    /// The label of an item of `kind`, from the stored id and name.
    fn of(kind: ContentKind, id: Uuid, name: String) -> Self {
        if kind == ContentKind::ImportantContact {
            Self::Contact(ContactCategoryRef {
                id: ContactCategoryId(id),
                name,
            })
        } else {
            Self::Category(CategoryRef {
                id: CategoryId(id),
                name,
            })
        }
    }
}

/// Who wrote an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ContentAuthor {
    #[schema(value_type = Uuid)]
    pub id: UserId,
    pub display_name: String,
}

/// The fixed public menu a Page sits under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PageMenu {
    Profile,
    Government,
    VillageData,
    Information,
}

impl PageMenu {
    /// The menus in the order the public navigation shows them.
    pub const ALL: [Self; 4] = [
        Self::Profile,
        Self::Government,
        Self::VillageData,
        Self::Information,
    ];

    /// The snake case text stored in `pages.parent_menu`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Profile => "profile",
            Self::Government => "government",
            Self::VillageData => "village_data",
            Self::Information => "information",
        }
    }

    /// The menu stored as `text`, or `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|menu| menu.as_str() == text)
    }

    fn from_db(text: &str) -> anyhow::Result<Self> {
        Self::parse(text).ok_or_else(|| anyhow::anyhow!("unknown stored page menu {text}"))
    }
}

/// One row of an admin content list: the shared fields, plus the few of a
/// kind that its list shows. Those stay null for the other kinds.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ContentSummary {
    pub id: ContentId,
    pub kind: ContentKind,
    pub title: String,
    pub status: ContentStatus,
    /// Set on the first publish, for the kinds with a detail page (D-25).
    pub slug: Option<String>,
    pub author: ContentAuthor,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub first_published_at: Option<OffsetDateTime>,
    /// Whether the signed-in User may edit it (D-23).
    pub can_edit: bool,
    /// The Category of a News Post or an Event; the Contact Category of an
    /// Important Contact.
    pub category: Option<ContentCategory>,
    /// Important Contacts only.
    pub phone: Option<String>,
    /// First day of an Announcement.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub starts_on: Option<Date>,
    /// Last day of an Announcement.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub ends_on: Option<Date>,
    /// Start of an Event.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub starts_at: Option<OffsetDateTime>,
    /// End of an Event.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub ends_at: Option<OffsetDateTime>,
    /// Whether an Event is cancelled; false for the other kinds.
    pub cancelled: bool,
    /// Where an Event takes place.
    pub location: Option<String>,
    /// The menu of a Page.
    pub parent_menu: Option<PageMenu>,
    /// The first ready photo of an Album.
    pub cover: Option<MediaRef>,
    /// Photos in an Album, ready or not.
    pub photo_count: Option<i64>,
    /// Transparency Documents only.
    pub document_type: Option<documents::DocumentType>,
    /// The fiscal year of a Transparency Document.
    pub fiscal_year: Option<i16>,
    /// The size of the PDF of a Transparency Document.
    pub file_bytes: Option<i64>,
}

// serde's `serialize_with` hands over a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
pub(crate) fn iso_date<S: Serializer>(date: &Date, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(
        &date
            .format(&Iso8601::DATE)
            .map_err(serde::ser::Error::custom)?,
    )
}

// serde's `serialize_with` hands over a reference.
#[allow(clippy::ref_option, clippy::trivially_copy_pass_by_ref)]
pub(crate) fn iso_date_opt<S: Serializer>(
    date: &Option<Date>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match date {
        Some(date) => iso_date(date, serializer),
        None => serializer.serialize_none(),
    }
}

/// How many items of the listed kind (and title filter) are in each status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct StatusCounts {
    pub draft: i64,
    pub submitted: i64,
    pub published: i64,
}

/// One page of an admin content list.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContentList {
    pub items: Vec<ContentSummary>,
    /// Items matching every filter, across pages.
    pub total: i64,
    pub counts: StatusCounts,
}

/// What `listContent` keeps.
#[derive(Debug, Clone)]
pub struct ListFilter {
    pub kind: ContentKind,
    pub status: Option<ContentStatus>,
    /// Case-insensitive substring of the title.
    pub q: Option<String>,
    /// Only the User's own items.
    pub mine: bool,
    /// Announcements only: where the period lies relative to `today`.
    pub effect: Option<announcements::Effect>,
    /// The date in the Village's time zone, for `effect`.
    pub today: Date,
    /// Events only: whether they are over, as of `now`.
    pub when: Option<events::When>,
    pub now: OffsetDateTime,
    /// Pages only: the menu they sit under; they are then listed in its order.
    pub menu: Option<PageMenu>,
    /// Transparency Documents only: the fiscal year.
    pub year: Option<i16>,
    /// From 1.
    pub page: i64,
}

/// The texts of an item joined for search, one per line, blanks left out.
/// Every kind stores it on each write.
#[must_use]
pub fn search_text(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

/// At most `max` characters of `text`, cut after a whole word and ended with
/// "…" when anything was cut.
#[must_use]
pub fn excerpt(text: &str, max: usize) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= max {
        return text;
    }
    // Leave room for the ellipsis.
    let room = max.saturating_sub(1);
    let head: String = text.chars().take(room).collect();
    let next_is_space = text.chars().nth(room).is_some_and(char::is_whitespace);
    let cut = if next_is_space {
        head.as_str()
    } else {
        head.rfind(' ')
            .map_or(head.as_str(), |space| &head[..space])
    };
    format!("{}…", cut.trim_end())
}

/// A trimmed title of 1 to [`TITLE_MAX`] characters, or a `title_length`
/// field error in `errors`.
pub fn validated_title(title: &str, errors: &mut Vec<FieldError>) -> String {
    let title = title.trim().to_owned();
    if !(1..=TITLE_MAX).contains(&title.chars().count()) {
        errors.push(invalid("title", "title_length"));
    }
    title
}

/// A trimmed optional text of at most `max` characters; blank is none.
pub fn optional_text(
    field: &str,
    text: Option<String>,
    max: usize,
    errors: &mut Vec<FieldError>,
) -> Option<String> {
    let text = text
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty());
    if text.as_ref().is_some_and(|text| text.chars().count() > max) {
        errors.push(invalid(field, "text_too_long"));
    }
    text
}

/// A body checked against the rich text allowlist (D-17), or a field error
/// (`body_invalid`, `body_too_large`) in `errors`.
pub fn validated_body(
    body: &Value,
    errors: &mut Vec<FieldError>,
) -> Option<rich_text::RichTextDoc> {
    rich_text::validate(body)
        .map_err(|error| {
            let code = match error {
                rich_text::RichTextError::NotADocument => "body_invalid",
                rich_text::RichTextError::TooLarge => "body_too_large",
            };
            errors.push(invalid("body", code));
        })
        .ok()
}

/// Whether a stored body has no text to publish.
#[must_use]
pub fn body_is_empty(body: &Value) -> bool {
    rich_text::validate(body).map_or(true, |doc| rich_text::plain_text(&doc).trim().is_empty())
}

fn not_found() -> ApiError {
    ApiError::NotFound("content_not_found")
}

/// An item under its row lock, as the workflow rules see it.
#[derive(Debug, Clone)]
pub struct LockedItem {
    pub id: ContentId,
    pub kind: ContentKind,
    pub title: String,
    pub status: ContentStatus,
    pub slug: Option<String>,
    pub author: UserId,
    pub updated_at: OffsetDateTime,
}

impl LockedItem {
    #[must_use]
    pub const fn state(&self) -> ItemState {
        ItemState {
            author: self.author,
            status: self.status,
        }
    }

    /// The `stale_write` check of every update and transition.
    ///
    /// # Errors
    /// 409 `stale_write` when `updated_at` is not the stored one.
    pub fn check_fresh(&self, updated_at: OffsetDateTime) -> Result<(), ApiError> {
        if self.updated_at == updated_at {
            Ok(())
        } else {
            Err(ApiError::Conflict("stale_write"))
        }
    }
}

/// Lock an item `FOR UPDATE` in the caller's transaction.
///
/// # Errors
/// 404 `content_not_found` for an unknown id, or an item of another kind than
/// `kind` (the route's).
pub async fn lock_item(
    conn: &mut PgConnection,
    id: ContentId,
    kind: Option<ContentKind>,
) -> Result<LockedItem, ApiError> {
    let row = sqlx::query!(
        r#"SELECT kind, title, status, slug, author_id AS "author_id: UserId", updated_at
           FROM content_items WHERE id = $1 FOR UPDATE"#,
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("locking the content item")?
    .ok_or_else(not_found)?;
    let item = LockedItem {
        id,
        kind: ContentKind::from_db(&row.kind)?,
        title: row.title,
        status: ContentStatus::from_db(&row.status)?,
        slug: row.slug,
        author: row.author_id,
        updated_at: row.updated_at,
    };
    if kind.is_some_and(|kind| kind != item.kind) {
        return Err(not_found());
    }
    Ok(item)
}

/// What each kind needs before it may be published; each kind's task adds
/// its arm.
///
/// # Errors
/// 422 as the kind's check says.
pub async fn publish_check(
    conn: &mut PgConnection,
    kind: ContentKind,
    id: ContentId,
) -> Result<(), ApiError> {
    match kind {
        ContentKind::NewsPost => news::publish_check(conn, id).await,
        ContentKind::Event => events::publish_check(conn, id).await,
        ContentKind::Page => pages::publish_check(conn, id).await,
        ContentKind::Album => albums::publish_check(conn, id).await,
        ContentKind::Announcement
        | ContentKind::ImportantContact
        | ContentKind::TransparencyDocument => Ok(()),
    }
}

/// The stored fields of a summary.
struct SummaryRow {
    id: Uuid,
    kind: String,
    title: String,
    status: String,
    slug: Option<String>,
    author_id: Uuid,
    author_name: String,
    updated_at: OffsetDateTime,
    first_published_at: Option<OffsetDateTime>,
    category_id: Option<Uuid>,
    category_name: Option<String>,
    phone: Option<String>,
    starts_on: Option<Date>,
    ends_on: Option<Date>,
    starts_at: Option<OffsetDateTime>,
    ends_at: Option<OffsetDateTime>,
    cancelled: bool,
    location: Option<String>,
    parent_menu: Option<String>,
    cover_asset_id: Option<Uuid>,
    photo_count: Option<i64>,
    document_type: Option<String>,
    fiscal_year: Option<i16>,
    file_bytes: Option<i64>,
}

impl SummaryRow {
    fn into_summary(
        self,
        actor: &Actor,
        cover: Option<MediaRef>,
    ) -> anyhow::Result<ContentSummary> {
        let status = ContentStatus::from_db(&self.status)?;
        let author = UserId(self.author_id);
        let can_edit = workflow::can_edit(actor, &ItemState { author, status }).is_ok();
        let kind = ContentKind::from_db(&self.kind)?;
        let category = self
            .category_id
            .zip(self.category_name)
            .map(|(id, name)| ContentCategory::of(kind, id, name));
        Ok(ContentSummary {
            id: ContentId(self.id),
            kind,
            title: self.title,
            status,
            slug: self.slug,
            author: ContentAuthor {
                id: author,
                display_name: self.author_name,
            },
            updated_at: self.updated_at,
            first_published_at: self.first_published_at,
            can_edit,
            category,
            phone: self.phone,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
            starts_at: self.starts_at,
            ends_at: self.ends_at,
            cancelled: self.cancelled,
            location: self.location,
            parent_menu: self
                .parent_menu
                .as_deref()
                .map(PageMenu::from_db)
                .transpose()?,
            cover,
            photo_count: self.photo_count,
            document_type: self
                .document_type
                .as_deref()
                .map(documents::DocumentType::from_db)
                .transpose()?,
            fiscal_year: self.fiscal_year,
            file_bytes: self.file_bytes,
        })
    }
}

/// Which rows [`summary_rows`] reads.
struct RowQuery<'a> {
    kind: Option<ContentKind>,
    id: Option<ContentId>,
    status: Option<ContentStatus>,
    q: Option<&'a str>,
    author: Option<UserId>,
    /// Announcements in effect as given, on the date.
    period: Option<(announcements::Effect, Date)>,
    /// Events over or not yet over at the instant.
    when: Option<(events::When, OffsetDateTime)>,
    /// Pages under the menu, in its order.
    menu: Option<PageMenu>,
    /// Transparency Documents of the fiscal year.
    year: Option<i16>,
    limit: i64,
    offset: i64,
}

/// The one query behind every summary, a single item's and a list's alike:
/// a kind that adds summary fields joins its table and selects them here.
async fn summary_rows(
    conn: &mut PgConnection,
    query: &RowQuery<'_>,
) -> Result<Vec<(SummaryRow, Option<MediaRef>)>, ApiError> {
    let rows = sqlx::query_as!(
        SummaryRow,
        r#"SELECT c.id, c.kind, c.title, c.status, c.slug, c.author_id,
                  u.display_name AS author_name, c.updated_at, c.first_published_at,
                  COALESCE(n.category_id, e.category_id, ic.contact_category_id)
                      AS "category_id?",
                  COALESCE(cat.name, cc.name) AS "category_name?",
                  ic.phone AS "phone?",
                  a.starts_on AS "starts_on?", a.ends_on AS "ends_on?",
                  e.starts_at AS "starts_at?", e.ends_at AS "ends_at?",
                  e.cancelled_at IS NOT NULL AS "cancelled!",
                  e.location AS "location?",
                  p.parent_menu AS "parent_menu?",
                  (SELECT ap.asset_id FROM album_photos ap
                   JOIN media_assets m ON m.id = ap.asset_id
                   WHERE ap.album_id = c.id AND m.kind = 'image' AND m.status = 'ready'
                   ORDER BY ap.position, ap.asset_id LIMIT 1) AS "cover_asset_id?",
                  CASE WHEN c.kind = 'album'
                       THEN (SELECT count(*) FROM album_photos ap WHERE ap.album_id = c.id)
                  END AS "photo_count?",
                  td.document_type AS "document_type?",
                  td.fiscal_year AS "fiscal_year?",
                  fa.bytes AS "file_bytes?"
           FROM content_items c
           JOIN users u ON u.id = c.author_id
           LEFT JOIN news_posts n ON n.item_id = c.id
           LEFT JOIN announcements a ON a.item_id = c.id
           LEFT JOIN events e ON e.item_id = c.id
           LEFT JOIN pages p ON p.item_id = c.id
           LEFT JOIN important_contacts ic ON ic.item_id = c.id
           LEFT JOIN transparency_documents td ON td.item_id = c.id
           LEFT JOIN media_assets fa ON fa.id = td.file_asset_id
           LEFT JOIN categories cat ON cat.id = COALESCE(n.category_id, e.category_id)
           LEFT JOIN contact_categories cc ON cc.id = ic.contact_category_id
           WHERE ($1::text IS NULL OR c.kind = $1)
             AND ($2::uuid IS NULL OR c.id = $2)
             AND ($3::text IS NULL OR c.status = $3)
             AND ($4::text IS NULL OR strpos(lower(c.title), lower($4)) > 0)
             AND ($5::uuid IS NULL OR c.author_id = $5)
             AND ($6::text IS NULL OR CASE $6
                    WHEN 'upcoming' THEN a.starts_on > $7
                    WHEN 'current' THEN a.starts_on <= $7 AND a.ends_on >= $7
                    WHEN 'ended' THEN a.ends_on < $7 END)
             AND ($8::text IS NULL OR CASE $8
                    WHEN 'upcoming' THEN e.ends_at >= $9
                    WHEN 'past' THEN e.ends_at < $9 END)
             AND ($10::text IS NULL OR p.parent_menu = $10)
             AND ($11::smallint IS NULL OR td.fiscal_year = $11)
           ORDER BY CASE WHEN $10::text IS NOT NULL THEN p.menu_position END,
                    CASE WHEN $8::text = 'upcoming' THEN e.starts_at END,
                    CASE WHEN $8::text = 'past' THEN e.starts_at END DESC,
                    CASE WHEN $10::text IS NULL THEN c.updated_at END DESC,
                    c.id DESC
           LIMIT $12 OFFSET $13"#,
        query.kind.map(ContentKind::as_str),
        query.id.map(|id| id.0),
        query.status.map(ContentStatus::as_str),
        query.q,
        query.author.map(|author| author.0),
        query.period.map(|(effect, _)| effect.as_str()),
        query.period.map(|(_, today)| today),
        query.when.map(|(when, _)| when.as_str()),
        query.when.map(|(_, now)| now),
        query.menu.map(PageMenu::as_str),
        query.year,
        query.limit,
        query.offset,
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading content summaries")?;
    let assets: Vec<Uuid> = rows.iter().filter_map(|row| row.cover_asset_id).collect();
    let mut covers = albums::covers(conn, &assets).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let cover = row.cover_asset_id.and_then(|id| covers.remove(&id));
            (row, cover)
        })
        .collect())
}

/// One item as its list row, as `actor` sees it.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn summary(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<ContentSummary, ApiError> {
    let query = RowQuery {
        kind: None,
        id: Some(id),
        status: None,
        q: None,
        author: None,
        period: None,
        when: None,
        menu: None,
        year: None,
        limit: 1,
        offset: 0,
    };
    let (row, cover) = summary_rows(conn, &query)
        .await?
        .pop()
        .ok_or_else(not_found)?;
    Ok(row.into_summary(actor, cover)?)
}

/// A page of items of one kind, newest change first, with the count of each
/// status for the kind and the title filter.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(
    db: &PgPool,
    actor: &Actor,
    filter: &ListFilter,
) -> Result<ContentList, ApiError> {
    let kind = filter.kind.as_str();
    let status = filter.status.map(ContentStatus::as_str);
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let query = RowQuery {
        kind: Some(filter.kind),
        id: None,
        status: filter.status,
        q: filter.q.as_deref(),
        author: filter.mine.then_some(actor.id),
        period: filter.effect.map(|effect| (effect, filter.today)),
        when: filter.when.map(|when| (when, filter.now)),
        menu: filter.menu,
        year: filter.year,
        limit: ADMIN_PAGE,
        offset: (filter.page - 1).saturating_mul(ADMIN_PAGE),
    };
    let rows = summary_rows(&mut conn, &query).await?;
    let totals = sqlx::query!(
        r#"SELECT
               count(*) FILTER (WHERE ($2::text IS NULL OR c.status = $2)
                                  AND (NOT $4 OR c.author_id = $5)
                                  AND ($6::text IS NULL OR CASE $6
                                         WHEN 'upcoming' THEN a.starts_on > $7
                                         WHEN 'current' THEN a.starts_on <= $7 AND a.ends_on >= $7
                                         WHEN 'ended' THEN a.ends_on < $7 END)
                                  AND ($8::text IS NULL OR CASE $8
                                         WHEN 'upcoming' THEN e.ends_at >= $9
                                         WHEN 'past' THEN e.ends_at < $9 END)
                                  AND ($10::text IS NULL OR p.parent_menu = $10)
                                  AND ($11::smallint IS NULL OR td.fiscal_year = $11)) AS "total!",
               count(*) FILTER (WHERE c.status = 'draft') AS "draft!",
               count(*) FILTER (WHERE c.status = 'submitted') AS "submitted!",
               count(*) FILTER (WHERE c.status = 'published') AS "published!"
           FROM content_items c
           LEFT JOIN announcements a ON a.item_id = c.id
           LEFT JOIN events e ON e.item_id = c.id
           LEFT JOIN pages p ON p.item_id = c.id
           LEFT JOIN transparency_documents td ON td.item_id = c.id
           WHERE c.kind = $1 AND ($3::text IS NULL OR strpos(lower(c.title), lower($3)) > 0)"#,
        kind,
        status,
        filter.q,
        filter.mine,
        actor.id.0,
        filter.effect.map(announcements::Effect::as_str),
        filter.today,
        filter.when.map(events::When::as_str),
        filter.now,
        filter.menu.map(PageMenu::as_str),
        filter.year,
    )
    .fetch_one(&mut *conn)
    .await
    .context("counting content")?;
    let items = rows
        .into_iter()
        .map(|(row, cover)| row.into_summary(actor, cover))
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(ContentList {
        items,
        total: totals.total,
        counts: StatusCounts {
            draft: totals.draft,
            submitted: totals.submitted,
            published: totals.published,
        },
    })
}

/// Move an item to another status (D-23). Publishing runs the kind's
/// [`publish_check`], fixes the Slug on the first publish and purges;
/// unpublishing purges too. A Transparency Document's PDF is copied to its
/// public path just before the publishing commit (and withdrawn again when
/// the commit fails) and withdrawn after an unpublishing commit.
///
/// # Errors
/// 404 `content_not_found`; 403 `permission_denied` or `content_not_editable`;
/// 409 `invalid_transition` or `stale_write`; 422 from the publish check.
pub async fn transition(
    state: &AppState,
    actor: &Actor,
    id: ContentId,
    t: Transition,
    updated_at: OffsetDateTime,
) -> Result<Outcome<ContentSummary>, ApiError> {
    let mut tx = state.db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, None).await?;
    let to = workflow::transition(actor, &item.state(), t)?;
    item.check_fresh(updated_at)?;
    if t == Transition::Publish {
        publish_check(&mut tx, item.kind, id).await?;
        if item.kind.is_slugged() && item.slug.is_none() {
            slug::assign(&mut tx, item.kind, id, &item.title).await?;
        }
    }
    sqlx::query!(
        "UPDATE content_items c
         SET status = $2,
             submitted_at = CASE $2 WHEN 'submitted' THEN t.at WHEN 'draft' THEN NULL
                                    ELSE c.submitted_at END,
             published_at = CASE $2 WHEN 'published' THEN t.at END,
             first_published_at = CASE $2 WHEN 'published'
                                       THEN COALESCE(c.first_published_at, t.at)
                                       ELSE c.first_published_at END,
             updated_at = t.at
         FROM (SELECT clock_timestamp() AS at) t
         WHERE c.id = $1",
        id.0,
        to.as_str(),
    )
    .execute(&mut *tx)
    .await
    .context("moving the content item")?;
    let (action, verb) = match t {
        Transition::Submit => (AuditAction::Submit, "Submitted"),
        Transition::Withdraw => (AuditAction::Withdraw, "Withdrew"),
        Transition::Publish => (AuditAction::Publish, "Published"),
        Transition::Unpublish => (AuditAction::Unpublish, "Unpublished"),
    };
    record(
        &mut tx,
        actor,
        action,
        &item,
        format!("{verb} {} {}", item.kind.noun(), item.title),
        Vec::new(),
    )
    .await?;
    let purge_job = if matches!(t, Transition::Publish | Transition::Unpublish) {
        Some(enqueue_purge(&mut tx).await?)
    } else {
        None
    };
    let value = summary(&mut tx, actor, id).await?;
    // A Transparency Document's PDF follows its status.
    let file = if item.kind == ContentKind::TransparencyDocument
        && matches!(t, Transition::Publish | Transition::Unpublish)
    {
        Some(documents::file_of(&mut tx, id).await?)
    } else {
        None
    };
    if let (Some(file), Transition::Publish) = (file, t) {
        documents::publish_file(state, &mut tx, file).await?;
    }
    if let (Some(file), Transition::Unpublish) = (file, t) {
        documents::enqueue_withdrawal(&mut tx, file).await?;
    }
    if let Err(error) = tx.commit().await {
        if let (Some(file), Transition::Publish) = (file, t) {
            documents::withdraw_file(state, file).await;
        }
        return Err(ApiError::Internal(
            anyhow::Error::new(error).context("committing the transition"),
        ));
    }
    if let (Some(file), Transition::Unpublish) = (file, t) {
        documents::withdraw_queued_file(state, file).await;
    }
    Ok(Outcome::Changed { value, purge_job })
}

/// Append an Audit Entry about `item`.
async fn record(
    conn: &mut PgConnection,
    actor: &Actor,
    action: AuditAction,
    item: &LockedItem,
    summary: String,
    changes: Vec<FieldChange>,
) -> Result<(), ApiError> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor.id),
            action,
            object_type: item.kind.as_str(),
            object_id: item.id.0.to_string(),
            summary,
            changes,
            residents: &[],
        },
    )
    .await?;
    Ok(())
}

/// Delete an item with its detail row and redirects. A Published item needs
/// Sudo Mode (D-31): `sudo` is the session's Sudo check, applied only then.
/// Returns the purge job when the item was public. The PDF of a Published
/// Transparency Document is withdrawn after the commit.
///
/// # Errors
/// 404 `content_not_found`; 403 `content_not_editable` or the error in `sudo`.
pub async fn delete(
    state: &AppState,
    actor: &Actor,
    id: ContentId,
    sudo: Result<(), ApiError>,
) -> Result<Option<i64>, ApiError> {
    let mut tx = state.db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, None).await?;
    if workflow::can_delete(actor, &item.state())? == DeleteNeeds::Sudo {
        sudo?;
    }
    let file = if item.kind == ContentKind::TransparencyDocument
        && item.status == ContentStatus::Published
    {
        Some(documents::file_of(&mut tx, id).await?)
    } else {
        None
    };
    sqlx::query!("DELETE FROM content_items WHERE id = $1", id.0)
        .execute(&mut *tx)
        .await
        .context("deleting the content item")?;
    record(
        &mut tx,
        actor,
        AuditAction::Delete,
        &item,
        format!("Deleted {} {}", item.kind.noun(), item.title),
        Vec::new(),
    )
    .await?;
    let purge_job = if item.status == ContentStatus::Published {
        Some(enqueue_purge(&mut tx).await?)
    } else {
        None
    };
    if let Some(file) = file {
        documents::enqueue_withdrawal(&mut tx, file).await?;
    }
    tx.commit().await.context("committing the deletion")?;
    if let Some(file) = file {
        documents::withdraw_queued_file(state, file).await;
    }
    Ok(purge_job)
}

/// Give an item that was published a new Slug on purpose (D-25); the old one
/// keeps answering with a redirect. Purges while the item is Published.
///
/// # Errors
/// 422 `validation_failed` (field `slug`, code `slug_invalid`); 404
/// `content_not_found`, also for a kind without Slugs; 409 `stale_write`,
/// `slug_taken` or `slug_not_fixed`.
pub async fn change_slug(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    new: &str,
    updated_at: OffsetDateTime,
) -> Result<Outcome<ContentSummary>, ApiError> {
    slug::check_format(new)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let item = lock_item(&mut tx, id, None).await?;
    if !item.kind.is_slugged() {
        return Err(not_found());
    }
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(updated_at)?;
    if item.slug.as_deref() == Some(new) {
        let value = summary(&mut tx, actor, id).await?;
        return writes::unchanged(tx, value).await;
    }
    let Some(current) = item.slug.as_deref() else {
        return Err(ApiError::Conflict("slug_not_fixed"));
    };
    slug::change(&mut tx, item.kind, id, current, new).await?;
    sqlx::query!(
        "UPDATE content_items SET updated_at = clock_timestamp() WHERE id = $1",
        id.0
    )
    .execute(&mut *tx)
    .await
    .context("touching the content item")?;
    let change = FieldChange {
        field: "slug".to_owned(),
        before: Value::String(current.to_owned()),
        after: Value::String(new.to_owned()),
        sensitive: false,
    };
    record(
        &mut tx,
        actor,
        AuditAction::Update,
        &item,
        format!("Changed the address of {} {}", item.kind.noun(), item.title),
        vec![change],
    )
    .await?;
    let purge_job = if item.status == ContentStatus::Published {
        Some(enqueue_purge(&mut tx).await?)
    } else {
        None
    };
    let value = summary(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the address")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// The page number of a public or admin list: 1 and up.
///
/// # Errors
/// 422 `validation_failed` (field `page`, code `invalid`).
pub fn page_number(page: Option<&str>) -> Result<i64, ApiError> {
    match page.map(str::trim).filter(|text| !text.is_empty()) {
        None => Ok(1),
        Some(text) => text
            .parse::<i64>()
            .ok()
            .filter(|page| (1..=1_000_000).contains(page))
            .ok_or_else(|| ApiError::Validation(vec![invalid("page", "invalid")])),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_text_skips_blank_parts() {
        assert_eq!(search_text(&["Judul", "  ", "Isi\n", ""]), "Judul\nIsi");
    }

    #[test]
    fn excerpt_cuts_on_a_word() {
        assert_eq!(excerpt("satu dua tiga", 20), "satu dua tiga");
        assert_eq!(excerpt("satu dua tiga", 10), "satu dua…");
        assert_eq!(excerpt("satu dua tiga", 9), "satu dua…");
        assert!(excerpt(&"kata ".repeat(100), 160).chars().count() <= 160);
        assert_eq!(excerpt("abcdefghij", 5), "abcd…");
    }

    #[test]
    fn kinds_round_trip() {
        for text in ["news_post", "important_contact", "transparency_document"] {
            assert_eq!(ContentKind::parse(text).unwrap().as_str(), text);
        }
        assert!(ContentKind::parse("blog").is_none());
        assert!(!ContentKind::ImportantContact.is_slugged());
    }
}
