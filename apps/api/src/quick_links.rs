//! Quick Links: the shortcuts under the home page search box. A status-less
//! ordered list, live when saved (D-23). Every write holds its change, Audit
//! Entry and cache purge job in one transaction and returns the job's id;
//! writes lock the Village row first, so they are serialised and number
//! positions safely (D-35).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::writes::{self, Outcome, enqueue_purge, invalid, lock_village};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{QuickLinkId, UserId},
    ordering,
};

const LABEL_MAX: usize = 30;
const TARGET_MAX: usize = 200;
/// How many Quick Links there may be.
const ITEMS_MAX: i64 = 6;
const OBJECT_TYPE: &str = "quick_link";

/// A Quick Link as the admin screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct QuickLink {
    pub id: QuickLinkId,
    pub label: String,
    pub target: String,
}

/// A Quick Link on the home page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicQuickLink {
    pub label: String,
    /// A path of the public site, such as `/berita`.
    pub target: String,
}

/// A new Quick Link, placed after the others.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewQuickLink {
    /// Trimmed, 1 to 30 characters.
    pub label: String,
    /// A path of the public site: starts with `/`, at most 200 characters.
    pub target: String,
}

/// The whole Quick Link as an Administrator edited it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QuickLinkUpdate {
    pub label: String,
    pub target: String,
}

/// The complete list of Quick Link ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct QuickLinkOrder {
    pub ids: Vec<Uuid>,
}

/// A stored Quick Link.
struct Row {
    id: Uuid,
    label: String,
    target: String,
}

impl From<Row> for QuickLink {
    fn from(row: Row) -> Self {
        Self {
            id: QuickLinkId(row.id),
            label: row.label,
            target: row.target,
        }
    }
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    label: String,
    target: String,
}

fn not_found() -> ApiError {
    ApiError::NotFound("quick_link_not_found")
}

/// Whether `target` is a path of the public site: it starts with a single `/`
/// (so it names no other host and has no scheme), holds no whitespace, control
/// character or backslash, and may carry a `?` query and a `#` fragment.
#[must_use]
pub fn is_site_path(target: &str) -> bool {
    target.starts_with('/')
        && !target.starts_with("//")
        && target
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control() && c != '\\')
}

fn validated(label: &str, target: &str) -> Result<Tracked, ApiError> {
    let mut errors = Vec::new();
    let label = label.trim().to_owned();
    match label.chars().count() {
        0 => errors.push(invalid("label", "required")),
        n if n > LABEL_MAX => errors.push(invalid("label", "text_too_long")),
        _ => {}
    }
    let target = target.trim().to_owned();
    if target.chars().count() > TARGET_MAX || !is_site_path(&target) {
        errors.push(invalid("target", "link_target_invalid"));
    }
    if errors.is_empty() {
        Ok(Tracked { label, target })
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// Every Quick Link, in order.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(db: &PgPool) -> Result<Vec<QuickLink>, ApiError> {
    let rows = sqlx::query_as!(
        Row,
        "SELECT id, label, target FROM quick_links ORDER BY position, id"
    )
    .fetch_all(db)
    .await
    .context("reading the quick links")?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// The Quick Links of the home page, in order.
///
/// # Errors
/// 404 `village_not_initialized` before setup.
pub async fn public(db: &PgPool) -> Result<Vec<PublicQuickLink>, ApiError> {
    writes::ensure_village(db).await?;
    Ok(list(db)
        .await?
        .into_iter()
        .map(|link| PublicQuickLink {
            label: link.label,
            target: link.target,
        })
        .collect())
}

/// Add a Quick Link after the others.
///
/// # Errors
/// 422 `validation_failed` (field `label`, codes `required`, `text_too_long`,
/// `too_many_items`; field `target`, code `link_target_invalid`); 404
/// `village_not_initialized`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: NewQuickLink,
) -> Result<(QuickLink, i64), ApiError> {
    let fields = validated(&input.label, &input.target)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM quick_links"#)
        .fetch_one(&mut *tx)
        .await
        .context("counting the quick links")?;
    if count >= ITEMS_MAX {
        return Err(ApiError::Validation(vec![invalid(
            "label",
            "too_many_items",
        )]));
    }
    let row = sqlx::query_as!(
        Row,
        "INSERT INTO quick_links (label, target, position)
         VALUES ($1, $2, (SELECT COALESCE(MAX(position), 0) + 1 FROM quick_links))
         RETURNING id, label, target",
        fields.label,
        fields.target,
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the quick link")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: row.id.to_string(),
            summary: format!("Created quick link {}", row.label),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the quick link")?;
    Ok((row.into(), job))
}

/// Replace a Quick Link's fields.
///
/// # Errors
/// 422 `validation_failed` as for [`create`]; 404 `quick_link_not_found`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: QuickLinkId,
    input: QuickLinkUpdate,
) -> Result<Outcome<QuickLink>, ApiError> {
    let fields = validated(&input.label, &input.target)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let before = sqlx::query_as!(
        Row,
        "SELECT id, label, target FROM quick_links WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("locking the quick link")?
    .ok_or_else(not_found)?;
    let changes = audit::diff(
        &Tracked {
            label: before.label.clone(),
            target: before.target.clone(),
        },
        &fields,
    );
    if changes.is_empty() {
        return writes::unchanged(tx, before.into()).await;
    }
    let after = sqlx::query_as!(
        Row,
        "UPDATE quick_links SET label = $2, target = $3 WHERE id = $1
         RETURNING id, label, target",
        id.0,
        fields.label,
        fields.target,
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the quick link")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated quick link {}", after.label),
            changes,
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the quick link")?;
    Ok(Outcome::Changed {
        value: after.into(),
        purge_job: Some(job),
    })
}

/// Delete a Quick Link.
///
/// # Errors
/// 404 `quick_link_not_found`.
pub async fn delete(db: &PgPool, actor: UserId, id: QuickLinkId) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let label = sqlx::query_scalar!(
        "DELETE FROM quick_links WHERE id = $1 RETURNING label",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("deleting the quick link")?
    .ok_or_else(not_found)?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Deleted quick link {label}"),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// Put the Quick Links in the submitted order. `None` when it is already the
/// current order: nothing is written.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current Quick Links.
pub async fn reorder(db: &PgPool, actor: UserId, ids: &[Uuid]) -> Result<Option<i64>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = sqlx::query_scalar!("SELECT id FROM quick_links ORDER BY position, id")
        .fetch_all(&mut *tx)
        .await
        .context("reading the quick links")?;
    ordering::check_order(ids, &current)?;
    if ids == current.as_slice() {
        tx.commit()
            .await
            .context("ending a reorder that changed nothing")?;
        return Ok(None);
    }
    let numbers: Vec<i32> = (0..).take(ids.len()).collect();
    sqlx::query!(
        "UPDATE quick_links SET position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE quick_links.id = t.id",
        ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the quick links")?;
    writes::record_reorder(&mut tx, actor, OBJECT_TYPE, "Quick links").await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(Some(job))
}
