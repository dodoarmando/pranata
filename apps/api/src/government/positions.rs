//! Positions: the village head, one head per Hamlet, and other posts (D-21,
//! D-35). Every write holds its change, Audit Entry and cache purge job in one
//! transaction and returns the job's id.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{TenureSummary, invalid, tenures};
use crate::writes::{self, Outcome, enqueue_purge, lock_village};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{PositionId, RegionUnitId, UserId},
    ordering,
};

const NAME_MAX: usize = 100;
const OBJECT_TYPE: &str = "position";

/// What a Position is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum PositionKind {
    /// The built-in head of the Village.
    VillageHead,
    /// The head of one Hamlet.
    HamletHead,
    /// Any other post, such as secretary or treasurer.
    Other,
}

impl PositionKind {
    pub(super) fn from_db(value: &str) -> anyhow::Result<Self> {
        match value {
            "village_head" => Ok(Self::VillageHead),
            "hamlet_head" => Ok(Self::HamletHead),
            "other" => Ok(Self::Other),
            other => anyhow::bail!("unknown stored position kind {other}"),
        }
    }
}

/// The kind a new Position is submitted as. The village head is built in, so
/// it is accepted only to answer with a field error.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NewPositionKind {
    VillageHead,
    HamletHead,
    Other,
}

/// A new Position.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPosition {
    /// `hamlet_head` or `other`; `village_head` is built in.
    pub kind: NewPositionKind,
    /// `other` only: trimmed, 1 to 100 characters, unique ignoring case.
    pub name: Option<String>,
    /// `hamlet_head` only: an active Hamlet without a head Position.
    pub hamlet_id: Option<Uuid>,
}

/// A Position's new name.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionUpdate {
    /// Trimmed, 1 to 100 characters, unique ignoring case. Not for a Hamlet
    /// head, whose title follows its Hamlet.
    pub name: String,
}

/// The complete list of Position ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PositionOrder {
    pub ids: Vec<Uuid>,
}

/// The Hamlet a head Position belongs to.
#[derive(Debug, Serialize, ToSchema)]
pub struct HamletRef {
    pub id: Uuid,
    /// Without the Hamlet term.
    pub name: String,
}

/// A Position as the Government screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct PositionDetail {
    pub id: PositionId,
    pub kind: PositionKind,
    /// The name, or "Kepala {term} {Hamlet}" for a Hamlet head.
    pub title: String,
    /// The stored name; null for a Hamlet head.
    pub name: Option<String>,
    pub hamlet: Option<HamletRef>,
    /// False while the Position or its Hamlet is inactive.
    pub is_active: bool,
    /// Who holds it now.
    pub current: Option<TenureSummary>,
}

/// The title of a Position: the stored name, or "Kepala {term} {hamlet}" for a
/// Hamlet head, so renaming the Hamlet or the term renames the Position.
#[must_use]
pub fn position_title(
    kind: PositionKind,
    name: Option<&str>,
    hamlet: Option<&str>,
    hamlet_term: &str,
) -> String {
    match (kind, hamlet) {
        (PositionKind::HamletHead, Some(hamlet)) => format!("Kepala {hamlet_term} {hamlet}"),
        _ => name.unwrap_or_default().to_owned(),
    }
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    name: Option<String>,
}

struct Row {
    id: Uuid,
    kind: String,
    name: Option<String>,
    is_active: bool,
    hamlet_id: Option<Uuid>,
    hamlet_name: Option<String>,
}

impl Row {
    fn detail(self, term: &str) -> anyhow::Result<PositionDetail> {
        let kind = PositionKind::from_db(&self.kind)?;
        let title = position_title(
            kind,
            self.name.as_deref(),
            self.hamlet_name.as_deref(),
            term,
        );
        Ok(PositionDetail {
            id: PositionId(self.id),
            kind,
            title,
            name: self.name,
            hamlet: self
                .hamlet_id
                .zip(self.hamlet_name)
                .map(|(id, name)| HamletRef { id, name }),
            is_active: self.is_active,
            // Filled in by `tenures::with_current` once the row is read.
            current: None,
        })
    }
}

fn not_found() -> ApiError {
    ApiError::NotFound("position_not_found")
}

fn position_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim();
    if (1..=NAME_MAX).contains(&name.chars().count()) {
        Ok(name.to_owned())
    } else {
        Err(invalid("name", "name_length"))
    }
}

/// Map a unique violation to the problem it means.
fn taken(error: sqlx::Error) -> ApiError {
    let code = error.as_database_error().and_then(|error| {
        if !error.is_unique_violation() {
            return None;
        }
        match error.constraint() {
            Some("positions_name_key") => Some("position_name_taken"),
            Some("positions_hamlet_head_key") => Some("hamlet_has_head_position"),
            _ => None,
        }
    });
    code.map_or_else(|| ApiError::from(error), ApiError::Conflict)
}

async fn hamlet_term(conn: &mut PgConnection) -> Result<String, ApiError> {
    sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_optional(conn)
        .await
        .context("reading the Hamlet term")?
        .ok_or(ApiError::NotFound("village_not_initialized"))
}

/// The Position, locked until the transaction ends.
async fn lock(conn: &mut PgConnection, id: PositionId) -> Result<Row, ApiError> {
    sqlx::query_as!(
        Row,
        r#"SELECT p.id, p.kind, p.name, p.is_active, p.hamlet_id, NULL::text AS "hamlet_name?"
           FROM positions p WHERE p.id = $1 FOR UPDATE"#,
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("locking the position")?
    .ok_or_else(not_found)
}

async fn detail(conn: &mut PgConnection, id: Uuid) -> Result<PositionDetail, ApiError> {
    let term = hamlet_term(conn).await?;
    let row = sqlx::query_as!(
        Row,
        r#"SELECT p.id, p.kind, p.name,
                p.is_active AND COALESCE(h.is_active, true) AS "is_active!",
                p.hamlet_id, h.name AS "hamlet_name?"
         FROM positions p LEFT JOIN region_units h ON h.id = p.hamlet_id
         WHERE p.id = $1"#,
        id
    )
    .fetch_one(conn)
    .await
    .context("reading the position")?;
    Ok(row.detail(&term)?)
}

async fn has_active_tenure(conn: &mut PgConnection, id: Uuid) -> Result<bool, ApiError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM tenures WHERE position_id = $1 AND ends_on IS NULL
           ) AS "held!""#,
        id
    )
    .fetch_one(conn)
    .await
    .context("checking the Tenures")?)
}

async fn with_current(db: &PgPool, position: PositionDetail) -> Result<PositionDetail, ApiError> {
    let mut positions = tenures::with_current(db, vec![position]).await?;
    positions
        .pop()
        .ok_or_else(|| anyhow::anyhow!("one Position gave none").into())
}

/// Every Position, in the order the Village lists them.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn list(db: &PgPool) -> Result<Vec<PositionDetail>, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let term = hamlet_term(&mut conn).await?;
    let rows = sqlx::query_as!(
        Row,
        r#"SELECT p.id, p.kind, p.name,
                p.is_active AND COALESCE(h.is_active, true) AS "is_active!",
                p.hamlet_id, h.name AS "hamlet_name?"
         FROM positions p LEFT JOIN region_units h ON h.id = p.hamlet_id
         ORDER BY p.position, p.id"#
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the positions")?;
    drop(conn);
    let positions = rows
        .into_iter()
        .map(|row| row.detail(&term))
        .collect::<anyhow::Result<_>>()?;
    tenures::with_current(db, positions).await
}

/// Add a Hamlet head or another post after the others.
///
/// # Errors
/// 422 `validation_failed` (field `kind`, code `position_kind_invalid`; field
/// `hamlet_id`, code `hamlet_not_found` or `invalid`; field `name`, code
/// `name_length`, `position_name_derived`); 409 `position_name_taken` or
/// `hamlet_has_head_position`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: NewPosition,
) -> Result<(PositionDetail, i64), ApiError> {
    let (kind, name, hamlet) = match input.kind {
        NewPositionKind::VillageHead => return Err(invalid("kind", "position_kind_invalid")),
        NewPositionKind::Other => {
            if input.hamlet_id.is_some() {
                return Err(invalid("hamlet_id", "invalid"));
            }
            let name = position_name(input.name.as_deref().unwrap_or_default())?;
            ("other", Some(name), None)
        }
        NewPositionKind::HamletHead => {
            if input.name.is_some() {
                return Err(invalid("name", "position_name_derived"));
            }
            let hamlet = input
                .hamlet_id
                .ok_or_else(|| invalid("hamlet_id", "hamlet_not_found"))?;
            ("hamlet_head", None, Some(RegionUnitId(hamlet)))
        }
    };

    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    if let Some(hamlet) = hamlet {
        // Shared, so the Hamlet cannot be deactivated meanwhile.
        let active = sqlx::query_scalar!(
            "SELECT is_active FROM region_units
             WHERE id = $1 AND level = 'hamlet' FOR SHARE",
            hamlet.0
        )
        .fetch_optional(&mut *tx)
        .await
        .context("reading the Hamlet")?;
        if active != Some(true) {
            return Err(invalid("hamlet_id", "hamlet_not_found"));
        }
    }
    let id = sqlx::query_scalar!(
        "INSERT INTO positions (kind, name, hamlet_id, position)
         VALUES ($1, $2, $3,
                 (SELECT COALESCE(MAX(position), 0) + 1 FROM positions))
         RETURNING id",
        kind,
        name,
        hamlet.map(|hamlet| hamlet.0),
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    let created = detail(&mut tx, id).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary: format!("Created position {}", created.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the position")?;
    Ok((created, job))
}

/// Rename a Position.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length` or
/// `position_name_derived`); 404 `position_not_found`; 409
/// `position_name_taken`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: PositionId,
    input: PositionUpdate,
) -> Result<Outcome<PositionDetail>, ApiError> {
    let name = position_name(&input.name)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let before = lock(&mut tx, id).await?;
    if PositionKind::from_db(&before.kind)? == PositionKind::HamletHead {
        return Err(invalid("name", "position_name_derived"));
    }
    let changes = audit::diff(
        &Tracked {
            name: before.name.clone(),
        },
        &Tracked {
            name: Some(name.clone()),
        },
    );
    if changes.is_empty() {
        return unchanged(db, tx, id).await;
    }
    sqlx::query!("UPDATE positions SET name = $2 WHERE id = $1", id.0, name)
        .execute(&mut *tx)
        .await
        .map_err(taken)?;
    let after = detail(&mut tx, id.0).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated position {}", after.title),
            changes,
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the position")?;
    Ok(Outcome::Changed {
        value: with_current(db, after).await?,
        purge_job: Some(job),
    })
}

/// Deactivate a Position nobody holds.
///
/// # Errors
/// 404 `position_not_found`; 409 `position_builtin` (the village head) or
/// `position_has_active_tenure`.
pub async fn deactivate(
    db: &PgPool,
    actor: UserId,
    id: PositionId,
) -> Result<Outcome<PositionDetail>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let position = lock(&mut tx, id).await?;
    if !position.is_active {
        return unchanged(db, tx, id).await;
    }
    if PositionKind::from_db(&position.kind)? == PositionKind::VillageHead {
        return Err(ApiError::Conflict("position_builtin"));
    }
    if has_active_tenure(&mut tx, id.0).await? {
        return Err(ApiError::Conflict("position_has_active_tenure"));
    }
    set_active(db, tx, actor, id, false).await
}

/// Reactivate a Position; a Hamlet head needs its Hamlet active.
///
/// # Errors
/// 404 `position_not_found`; 409 `region_parent_inactive`.
pub async fn reactivate(
    db: &PgPool,
    actor: UserId,
    id: PositionId,
) -> Result<Outcome<PositionDetail>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    // Region rows before Position rows, as Region writers lock them.
    let hamlet = sqlx::query_scalar!("SELECT hamlet_id FROM positions WHERE id = $1", id.0)
        .fetch_optional(&mut *tx)
        .await
        .context("reading the position")?
        .ok_or_else(not_found)?;
    if let Some(hamlet) = hamlet {
        let active = sqlx::query_scalar!(
            "SELECT is_active FROM region_units WHERE id = $1 FOR SHARE",
            hamlet
        )
        .fetch_one(&mut *tx)
        .await
        .context("reading the Hamlet")?;
        if !active {
            return Err(ApiError::Conflict("region_parent_inactive"));
        }
    }
    if lock(&mut tx, id).await?.is_active {
        return unchanged(db, tx, id).await;
    }
    set_active(db, tx, actor, id, true).await
}

/// The Position as it stands, for a write that changed nothing.
async fn unchanged(
    db: &PgPool,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    id: PositionId,
) -> Result<Outcome<PositionDetail>, ApiError> {
    let shown = detail(&mut tx, id.0).await?;
    tx.commit()
        .await
        .context("ending the position transaction")?;
    Ok(Outcome::Unchanged(with_current(db, shown).await?))
}

async fn set_active(
    db: &PgPool,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    actor: UserId,
    id: PositionId,
    active: bool,
) -> Result<Outcome<PositionDetail>, ApiError> {
    sqlx::query!(
        "UPDATE positions SET is_active = $2 WHERE id = $1",
        id.0,
        active
    )
    .execute(&mut *tx)
    .await
    .context("changing the activity")?;
    let shown = detail(&mut tx, id.0).await?;
    let (action, verb) = if active {
        (AuditAction::Reactivate, "Reactivated")
    } else {
        (AuditAction::Deactivate, "Deactivated")
    };
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("{verb} position {}", shown.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the position")?;
    Ok(Outcome::Changed {
        value: with_current(db, shown).await?,
        purge_job: Some(job),
    })
}

/// Put the Positions in the submitted order.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current Positions.
pub async fn reorder(db: &PgPool, actor: UserId, ids: &[Uuid]) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = sqlx::query_scalar!("SELECT id FROM positions ORDER BY position, id")
        .fetch_all(&mut *tx)
        .await
        .context("reading the positions")?;
    ordering::check_order(ids, &current)?;
    let numbers: Vec<i32> = (0..).take(ids.len()).collect();
    sqlx::query!(
        "UPDATE positions SET position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE positions.id = t.id",
        ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the positions")?;
    writes::record_reorder(&mut tx, actor, OBJECT_TYPE, "Positions").await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(job)
}
