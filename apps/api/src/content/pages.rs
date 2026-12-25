//! Pages: undated content under one of four fixed public menus (D-23). A
//! Page is addressed at `/halaman/{slug}` whatever its menu, so moving it to
//! another menu never breaks a link; the menu only places it in the
//! navigation, where `menu_position` orders it.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ContentAuthor, ContentKind, ContentStatus, PageMenu, body_is_empty, lock_item, search_text,
    slug, validated_body, validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{ContentId, UserId},
    media::{self, MediaRef},
    ordering,
    rich_text::{self, RichTextDoc},
    writes::{self, Outcome, enqueue_purge, invalid, lock_village},
};

const KIND: ContentKind = ContentKind::Page;
const OBJECT_TYPE: &str = "page";

/// A Page as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Page {
    pub id: ContentId,
    pub title: String,
    /// The sanitized `ProseMirror` document.
    #[schema(value_type = Object)]
    pub body: Value,
    pub parent_menu: PageMenu,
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

/// A new Page, saved as a Draft by its author and placed last in its menu.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPage {
    /// Trimmed, 1 to 150 characters.
    pub title: String,
    /// A `ProseMirror` document; sanitized against the allowlist.
    #[schema(value_type = Object)]
    pub body: Value,
    /// `profile`, `government`, `village_data` or `information`.
    #[schema(value_type = PageMenu)]
    pub parent_menu: String,
}

/// Every field of a Page, as its editor saves it. A change of menu places the
/// Page last in the new one.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PageUpdate {
    pub title: String,
    #[schema(value_type = Object)]
    pub body: Value,
    #[schema(value_type = PageMenu)]
    pub parent_menu: String,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The ids of every Page of a menu, in the wanted order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PageOrder {
    #[schema(value_type = PageMenu)]
    pub parent_menu: String,
    /// Every Page of the menu, whatever its status, each once.
    pub ids: Vec<Uuid>,
}

/// A Published Page in the public navigation.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicPageLink {
    pub slug: String,
    pub title: String,
    pub parent_menu: PageMenu,
}

/// A Published Page on its own address.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicPage {
    pub slug: String,
    pub title: String,
    /// The body rendered by the server (D-17).
    pub html: String,
    pub parent_menu: PageMenu,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a public address of a Page leads to: the Page, or its current Slug
/// when the address is an old one (D-25).
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum PublicPageLookup {
    Found { item: Box<PublicPage> },
    Moved { slug: String },
}

/// The validated fields of a write.
struct Fields {
    title: String,
    body: RichTextDoc,
    menu: PageMenu,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    body: &'a Value,
    parent_menu: &'a str,
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            body: self.body.as_value(),
            parent_menu: self.menu.as_str(),
        }
    }

    fn search_text(&self) -> String {
        search_text(&[&self.title, &rich_text::plain_text(&self.body)])
    }
}

/// A menu named in a request, or an `invalid` field error in `errors`.
pub fn validated_menu(field: &str, text: &str, errors: &mut Vec<FieldError>) -> Option<PageMenu> {
    let menu = PageMenu::parse(text.trim());
    if menu.is_none() {
        errors.push(invalid(field, "invalid"));
    }
    menu
}

fn validated(title: &str, body: &Value, menu: &str) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let body = validated_body(body, &mut errors);
    let menu = validated_menu("parent_menu", menu, &mut errors);
    match (body, menu) {
        (Some(body), Some(menu)) if errors.is_empty() => Ok(Fields { title, body, menu }),
        _ => Err(ApiError::Validation(errors)),
    }
}

/// A Page as `actor` sees it in the editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<Page, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.slug, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  p.body, p.parent_menu
           FROM content_items c
           JOIN pages p ON p.item_id = c.id
           JOIN users u ON u.id = c.author_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("reading the page")?
    .ok_or(ApiError::NotFound("content_not_found"))?;
    let status = ContentStatus::from_db(&row.status)?;
    let state = ItemState {
        author: row.author_id,
        status,
    };
    Ok(Page {
        id,
        title: row.title,
        body: row.body,
        parent_menu: PageMenu::from_db(&row.parent_menu)?,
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

/// A Page for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(db: &PgPool, actor: &Actor, id: ContentId) -> Result<Page, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id).await
}

/// The position after the last Page of `menu`.
async fn next_position(conn: &mut PgConnection, menu: PageMenu) -> Result<i32, ApiError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX(menu_position) + 1, 0) AS "position!"
           FROM pages WHERE parent_menu = $1"#,
        menu.as_str()
    )
    .fetch_one(conn)
    .await
    .context("reading the last position of the menu")?)
}

/// Save a new Page as a Draft by `actor`, last in its menu. Nothing public
/// changes, so nothing is purged.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field `body`,
/// codes `body_invalid`, `body_too_large`; field `parent_menu`, code
/// `invalid`).
pub async fn create(db: &PgPool, actor: &Actor, input: NewPage) -> Result<Page, ApiError> {
    let fields = validated(&input.title, &input.body, &input.parent_menu)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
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
    let position = next_position(&mut tx, fields.menu).await?;
    sqlx::query!(
        "INSERT INTO pages (item_id, parent_menu, body, menu_position) VALUES ($1, $2, $3, $4)",
        id.0,
        fields.menu.as_str(),
        fields.body.as_value(),
        position,
    )
    .execute(&mut *tx)
    .await
    .context("saving the page")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Created page {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id).await?;
    tx.commit().await.context("committing the page")?;
    Ok(created)
}

/// Replace every field of a Page. The edit rule is checked under the row lock
/// before the stale check. Purges only while it is Published.
///
/// # Errors
/// 422 as for [`create`]; while the Page is Published also the publish rule:
/// 422 `validation_failed` (field `body`, code `body_required`); 404
/// `content_not_found`; 403 `content_not_editable`; 409 `stale_write`.
pub async fn update(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: PageUpdate,
) -> Result<Outcome<Page>, ApiError> {
    let fields = validated(&input.title, &input.body, &input.parent_menu)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    // The Village first, then the row: a menu change reads the menu's last
    // position, which a reorder or another change must not move meanwhile.
    lock_village(&mut tx).await?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        "SELECT body, parent_menu FROM pages WHERE item_id = $1",
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the page")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            body: &before.body,
            parent_menu: &before.parent_menu,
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
    if before.parent_menu == fields.menu.as_str() {
        sqlx::query!(
            "UPDATE pages SET body = $2 WHERE item_id = $1",
            id.0,
            fields.body.as_value(),
        )
        .execute(&mut *tx)
        .await
        .context("updating the page")?;
    } else {
        let position = next_position(&mut tx, fields.menu).await?;
        sqlx::query!(
            "UPDATE pages SET body = $2, parent_menu = $3, menu_position = $4 WHERE item_id = $1",
            id.0,
            fields.body.as_value(),
            fields.menu.as_str(),
            position,
        )
        .execute(&mut *tx)
        .await
        .context("updating the page")?;
    }
    if item.status == ContentStatus::Published {
        publish_check(&mut tx, id).await?;
    }
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated page {}", fields.title),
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
    tx.commit().await.context("committing the page")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// Put the Pages of `menu` in the submitted order. Returns the purge job, or
/// `None` when the order did not change.
///
/// # Errors
/// 422 `validation_failed` (field `parent_menu`, code `invalid`);
/// 422 `order_mismatch` unless `ids` is exactly the Pages of the menu.
pub async fn reorder(
    db: &PgPool,
    actor: UserId,
    input: &PageOrder,
) -> Result<Option<i64>, ApiError> {
    let mut errors = Vec::new();
    let menu = validated_menu("parent_menu", &input.parent_menu, &mut errors);
    let Some(menu) = menu else {
        return Err(ApiError::Validation(errors));
    };
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = sqlx::query_scalar!(
        "SELECT item_id FROM pages WHERE parent_menu = $1 ORDER BY menu_position, item_id",
        menu.as_str()
    )
    .fetch_all(&mut *tx)
    .await
    .context("reading the pages of the menu")?;
    ordering::check_order(&input.ids, &current)?;
    if input.ids == current {
        tx.commit()
            .await
            .context("ending a reorder that changed nothing")?;
        return Ok(None);
    }
    let numbers: Vec<i32> = (0..).take(input.ids.len()).collect();
    sqlx::query!(
        "UPDATE pages SET menu_position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE pages.item_id = t.id",
        &input.ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the pages")?;
    writes::record_reorder(&mut tx, actor, OBJECT_TYPE, "Pages").await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(Some(job))
}

/// What a Page needs before it may be published.
///
/// # Errors
/// 422 `validation_failed` (field `body`, code `body_required`) for a body
/// without text.
pub async fn publish_check(conn: &mut PgConnection, id: ContentId) -> Result<(), ApiError> {
    let body = sqlx::query_scalar!("SELECT body FROM pages WHERE item_id = $1", id.0)
        .fetch_one(conn)
        .await
        .context("reading the page")?;
    if body_is_empty(&body) {
        return Err(ApiError::Validation(vec![invalid("body", "body_required")]));
    }
    Ok(())
}

/// The Published Pages for the navigation: by menu in the fixed menu order,
/// then by position. The route checks for the Village first
/// ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(db: &PgPool) -> Result<Vec<PublicPageLink>, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, p.parent_menu
           FROM content_items c
           JOIN pages p ON p.item_id = c.id
           WHERE c.kind = 'page' AND c.status = 'published'
           ORDER BY CASE p.parent_menu WHEN 'profile' THEN 0 WHEN 'government' THEN 1
                                       WHEN 'village_data' THEN 2 ELSE 3 END,
                    p.menu_position, c.id"#
    )
    .fetch_all(db)
    .await
    .context("listing public pages")?;
    rows.into_iter()
        .map(|row| {
            Ok(PublicPageLink {
                slug: row.slug,
                title: row.title,
                parent_menu: PageMenu::from_db(&row.parent_menu)?,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()
        .map_err(ApiError::from)
}

/// The Page at `slug`, or where an old Slug moved to. Links to `own_host`
/// count as internal. The route checks for the Village first
/// ([`writes::ensure_village`]).
///
/// # Errors
/// 404 `not_found` when no Published Page has or had the Slug.
pub async fn public_detail(
    db: &PgPool,
    slug: &str,
    own_host: &str,
) -> Result<PublicPageLookup, ApiError> {
    match slug::resolve(db, KIND, slug).await? {
        None => Err(ApiError::NotFound("not_found")),
        Some(slug::Resolved::Moved { slug }) => Ok(PublicPageLookup::Moved { slug }),
        Some(slug::Resolved::Current(id)) => Ok(PublicPageLookup::Found {
            item: Box::new(public_page(db, id, own_host).await?),
        }),
    }
}

/// A Published Page by id, read in one query that checks the status again: a
/// Page unpublished or deleted after its Slug resolved is 404.
///
/// # Errors
/// 404 `not_found` unless `id` is a Published Page.
pub async fn public_page(
    db: &PgPool,
    id: ContentId,
    own_host: &str,
) -> Result<PublicPage, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.slug AS "slug!", c.title, c.updated_at, p.body, p.parent_menu
           FROM content_items c
           JOIN pages p ON p.item_id = c.id
           WHERE c.id = $1 AND c.kind = 'page' AND c.status = 'published'"#,
        id.0
    )
    .fetch_optional(db)
    .await
    .context("reading the public page")?
    .ok_or(ApiError::NotFound("not_found"))?;
    let doc = rich_text::validate(&row.body).context("stored page body is invalid")?;
    let mut ids: HashSet<Uuid> = HashSet::new();
    rich_text::image_ids(doc.as_value(), &mut ids);
    let ids: Vec<Uuid> = ids.into_iter().collect();
    let images: HashMap<Uuid, MediaRef> = media::refs(db, &ids).await?;
    let html = rich_text::to_html_for_site(&doc, own_host, &|id| images.get(&id).cloned());
    Ok(PublicPage {
        slug: row.slug,
        title: row.title,
        html,
        parent_menu: PageMenu::from_db(&row.parent_menu)?,
        updated_at: row.updated_at,
    })
}
