//! The Village's internal region tree: Hamlets, optional RWs and RTs (D-21,
//! D-35). Every write holds its change, Audit Entry and cache purge job in one
//! transaction and returns the job's id.

use std::collections::HashMap;

use anyhow::Context;
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    government::{OfficialRef, tenures},
    ids::{RegionUnitId, UserId},
    ordering,
    writes::{self, Outcome},
};

pub(crate) const NAME_MAX: usize = 60;
const NUMBER_MAX: i32 = 999;

const OBJECT_TYPE: &str = "region_unit";

/// Which level of the tree a Region Unit sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RegionLevel {
    Hamlet,
    Rw,
    Rt,
}

impl RegionLevel {
    fn as_str(self) -> &'static str {
        match self {
            Self::Hamlet => "hamlet",
            Self::Rw => "rw",
            Self::Rt => "rt",
        }
    }

    fn from_db(value: &str) -> anyhow::Result<Self> {
        match value {
            "hamlet" => Ok(Self::Hamlet),
            "rw" => Ok(Self::Rw),
            "rt" => Ok(Self::Rt),
            other => anyhow::bail!("unknown stored region level {other}"),
        }
    }

    /// How audit summaries name the level.
    fn label(self) -> &'static str {
        match self {
            Self::Hamlet => "hamlet",
            Self::Rw => "RW",
            Self::Rt => "RT",
        }
    }
}

/// An RT, under an RW or directly under a Hamlet.
#[derive(Debug, Serialize, ToSchema)]
pub struct RtNode {
    pub id: Uuid,
    pub number: i16,
    pub is_active: bool,
}

/// An RW with its RTs.
#[derive(Debug, Serialize, ToSchema)]
pub struct RwNode {
    pub id: Uuid,
    pub number: i16,
    pub is_active: bool,
    /// By number.
    pub rts: Vec<RtNode>,
}

/// A Hamlet with what hangs under it.
#[derive(Debug, Serialize, ToSchema)]
pub struct HamletNode {
    pub id: Uuid,
    /// Without the Hamlet term.
    pub name: String,
    pub is_active: bool,
    /// The Official heading the Hamlet.
    pub head: Option<OfficialRef>,
    /// By number; empty when the Village has no RW level.
    pub rws: Vec<RwNode>,
    /// By number; the RTs directly under the Hamlet when the Village has no
    /// RW level.
    pub rts: Vec<RtNode>,
}

/// The whole tree, Hamlets in the order the Village lists them.
#[derive(Debug, Serialize, ToSchema)]
pub struct RegionTree {
    pub hamlet_term: String,
    pub has_rw: bool,
    pub hamlets: Vec<HamletNode>,
}

/// The unit a child was added to the tree as.
#[derive(Debug, Serialize, ToSchema)]
pub struct RegionChild {
    pub id: Uuid,
    /// `rw` or `rt`.
    pub level: RegionLevel,
    pub number: i16,
}

/// A Region Unit after an edit, deactivation or reactivation.
#[derive(Debug, Serialize, ToSchema)]
pub struct RegionUnit {
    pub id: Uuid,
    pub level: RegionLevel,
    /// Hamlets only.
    pub name: Option<String>,
    /// RWs and RTs only.
    pub number: Option<i16>,
    pub is_active: bool,
}

/// The edit an Administrator submits.
#[derive(Debug, serde::Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegionUnitUpdate {
    /// A Hamlet's new name, 1 to 60 characters.
    pub name: Option<String>,
    /// An RW's or RT's new number, 1 to 999.
    pub number: Option<i32>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    name: Option<String>,
    number: Option<i16>,
}

struct Row {
    id: Uuid,
    level: String,
    parent_id: Option<Uuid>,
    name: Option<String>,
    number: Option<i16>,
    is_active: bool,
}

impl Row {
    /// How audit summaries name the unit.
    fn label(&self) -> anyhow::Result<String> {
        Ok(match &self.name {
            Some(name) => name.clone(),
            None => format!(
                "{} {}",
                RegionLevel::from_db(&self.level)?.label(),
                self.number.unwrap_or_default()
            ),
        })
    }

    fn unit(&self) -> anyhow::Result<RegionUnit> {
        Ok(RegionUnit {
            id: self.id,
            level: RegionLevel::from_db(&self.level)?,
            name: self.name.clone(),
            number: self.number,
            is_active: self.is_active,
        })
    }
}

fn invalid(field: &str, code: &str) -> ApiError {
    ApiError::Validation(vec![writes::invalid(field, code)])
}

fn not_found() -> ApiError {
    ApiError::NotFound("region_unit_not_found")
}

fn hamlet_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim();
    if (1..=NAME_MAX).contains(&name.chars().count()) {
        Ok(name.to_owned())
    } else {
        Err(invalid("name", "name_length"))
    }
}

fn unit_number(number: i32) -> Result<i16, ApiError> {
    i16::try_from(number)
        .ok()
        .filter(|_| (1..=NUMBER_MAX).contains(&number))
        .ok_or_else(|| invalid("number", "number_invalid"))
}

/// Map a unique violation to the problem it means.
fn taken(error: sqlx::Error) -> ApiError {
    let code = error.as_database_error().and_then(|error| {
        if !error.is_unique_violation() {
            return None;
        }
        match error.constraint() {
            Some("region_units_hamlet_name_key") => Some("region_name_taken"),
            Some("region_units_rw_number_key" | "region_units_rt_number_key") => {
                Some("region_number_taken")
            }
            _ => None,
        }
    });
    code.map_or_else(|| ApiError::from(error), ApiError::Conflict)
}

/// The unit, locked until the transaction ends.
async fn lock(conn: &mut PgConnection, id: RegionUnitId) -> Result<Row, ApiError> {
    sqlx::query_as!(
        Row,
        "SELECT id, level, parent_id, name, number, is_active
         FROM region_units WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("locking the region unit")?
    .ok_or_else(not_found)
}

/// Whether the Village has an RW level. `exclusive` also stops a concurrent
/// change of the setting (or of the Hamlet list) while the transaction runs.
async fn has_rw(conn: &mut PgConnection, exclusive: bool) -> Result<bool, ApiError> {
    let row = if exclusive {
        sqlx::query_scalar!("SELECT region_has_rw FROM village WHERE id = 1 FOR UPDATE")
            .fetch_optional(conn)
            .await
    } else {
        sqlx::query_scalar!("SELECT region_has_rw FROM village WHERE id = 1 FOR SHARE")
            .fetch_optional(conn)
            .await
    }
    .context("reading the RW level setting")?;
    row.ok_or(ApiError::NotFound("village_not_initialized"))
}

fn rt_node(row: &Row) -> Option<RtNode> {
    Some(RtNode {
        id: row.id,
        number: row.number?,
        is_active: row.is_active,
    })
}

/// The whole tree for the editor.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn tree(db: &PgPool) -> Result<RegionTree, ApiError> {
    let village = sqlx::query!("SELECT hamlet_term, region_has_rw FROM village WHERE id = 1")
        .fetch_optional(db)
        .await
        .context("reading the village")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    let rows = sqlx::query_as!(
        Row,
        "SELECT id, level, parent_id, name, number, is_active
         FROM region_units ORDER BY position, id"
    )
    .fetch_all(db)
    .await
    .context("reading the region units")?;

    let heads = tenures::hamlet_heads(db).await?;
    Ok(RegionTree {
        hamlet_term: village.hamlet_term,
        has_rw: village.region_has_rw,
        hamlets: build_hamlets(&rows, &heads),
    })
}

/// Nest the rows (already in `position` order) into Hamlets, RWs and RTs.
fn build_hamlets(rows: &[Row], heads: &HashMap<Uuid, OfficialRef>) -> Vec<HamletNode> {
    let mut children: HashMap<Uuid, Vec<&Row>> = HashMap::new();
    for row in rows {
        if let Some(parent) = row.parent_id {
            children.entry(parent).or_default().push(row);
        }
    }
    // The children of one parent that sit on `level`, by number.
    let of = |parent: Uuid, level: &str| {
        let mut found: Vec<&Row> = children
            .get(&parent)
            .into_iter()
            .flatten()
            .copied()
            .filter(|row| row.level == level)
            .collect();
        found.sort_by_key(|row| row.number);
        found
    };
    let rts_of = |parent: Uuid| -> Vec<RtNode> {
        of(parent, "rt").into_iter().filter_map(rt_node).collect()
    };
    rows.iter()
        .filter(|row| row.level == "hamlet")
        .map(|hamlet| HamletNode {
            id: hamlet.id,
            name: hamlet.name.clone().unwrap_or_default(),
            is_active: hamlet.is_active,
            head: heads.get(&hamlet.id).cloned(),
            rws: of(hamlet.id, "rw")
                .into_iter()
                .filter_map(|rw| {
                    Some(RwNode {
                        id: rw.id,
                        number: rw.number?,
                        is_active: rw.is_active,
                        rts: rts_of(rw.id),
                    })
                })
                .collect(),
            rts: rts_of(hamlet.id),
        })
        .collect()
}

/// Add a Hamlet after the others.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length`); 409
/// `region_name_taken`.
pub async fn create_hamlet(
    db: &PgPool,
    actor: UserId,
    name: &str,
) -> Result<(HamletNode, i64), ApiError> {
    let name = hamlet_name(name)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    // Serialises the position of concurrent Hamlets.
    has_rw(&mut tx, true).await?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO region_units (level, name, position)
           VALUES ('hamlet', $1,
                   (SELECT COALESCE(MAX(position), 0) + 1
                    FROM region_units WHERE level = 'hamlet'))
           RETURNING id"#,
        name
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary: format!("Created hamlet {name}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the hamlet")?;
    Ok((
        HamletNode {
            id,
            name,
            is_active: true,
            head: None,
            rws: Vec::new(),
            rts: Vec::new(),
        },
        job,
    ))
}

/// Add an RW or RT under a unit; the parent decides which.
///
/// # Errors
/// 422 `validation_failed` (field `number`, code `number_invalid`; field
/// `parent_id`, code `region_parent_invalid`); 404 `region_unit_not_found`;
/// 409 `region_parent_inactive` or `region_number_taken`.
pub async fn create_child(
    db: &PgPool,
    actor: UserId,
    parent: RegionUnitId,
    number: i32,
) -> Result<(RegionChild, i64), ApiError> {
    let number = unit_number(number)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    // Lock order: the village row, then region rows (as `reorder_hamlets` and
    // `create_hamlet` do), so concurrent writes cannot deadlock.
    let village_has_rw = has_rw(&mut tx, false).await?;
    let parent = lock(&mut tx, parent).await?;
    let level = match RegionLevel::from_db(&parent.level)? {
        RegionLevel::Hamlet if village_has_rw => RegionLevel::Rw,
        RegionLevel::Hamlet | RegionLevel::Rw => RegionLevel::Rt,
        RegionLevel::Rt => return Err(invalid("parent_id", "region_parent_invalid")),
    };
    if !parent.is_active {
        return Err(ApiError::Conflict("region_parent_inactive"));
    }
    let id = sqlx::query_scalar!(
        "INSERT INTO region_units (level, parent_id, number)
         VALUES ($1, $2, $3) RETURNING id",
        level.as_str(),
        parent.id,
        number,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary: format!("Created {} {number}", level.label()),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the region unit")?;
    Ok((RegionChild { id, level, number }, job))
}

/// Rename a Hamlet or renumber an RW or RT.
///
/// # Errors
/// 422 `validation_failed` (fields `name`, `number`; codes `name_length`,
/// `number_invalid`, `invalid`); 404 `region_unit_not_found`; 409
/// `region_name_taken` or `region_number_taken`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: RegionUnitId,
    input: RegionUnitUpdate,
) -> Result<Outcome<RegionUnit>, ApiError> {
    let name = input.name.as_deref().map(hamlet_name).transpose()?;
    let number = input.number.map(unit_number).transpose()?;

    let mut tx = db.begin().await.context("starting transaction")?;
    let before = lock(&mut tx, id).await?;
    let level = RegionLevel::from_db(&before.level)?;
    let (name, number) = match (level, name, number) {
        (RegionLevel::Hamlet, Some(name), None) => (Some(name), None),
        (RegionLevel::Rw | RegionLevel::Rt, None, Some(number)) => (None, Some(number)),
        (RegionLevel::Hamlet, _, _) => {
            return Err(invalid("name", "invalid"));
        }
        (_, _, _) => return Err(invalid("number", "invalid")),
    };
    let changes = audit::diff(
        &Tracked {
            name: before.name.clone(),
            number: before.number,
        },
        &Tracked {
            name: name.clone().or_else(|| before.name.clone()),
            number: number.or(before.number),
        },
    );
    if changes.is_empty() {
        return unchanged(tx, &before).await;
    }
    let after = sqlx::query_as!(
        Row,
        "UPDATE region_units
         SET name = COALESCE($2, name), number = COALESCE($3, number)
         WHERE id = $1
         RETURNING id, level, parent_id, name, number, is_active",
        id.0,
        name,
        number,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    let label = after.label()?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated {label}"),
            changes,
            residents: &[],
        },
    )
    .await?;
    let job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the region unit")?;
    Ok(Outcome::Changed {
        value: after.unit()?,
        purge_job: Some(job),
    })
}

/// Deactivate a unit whose children are all inactive, whose head Position,
/// for a Hamlet, nobody holds, and where, for an RT, no Family lives (D-72).
///
/// # Errors
/// 404 `region_unit_not_found`; 409 `region_unit_has_active_children`,
/// `position_has_active_tenure` while a Hamlet's head Position is held, or
/// `region_unit_has_families`.
pub async fn deactivate(
    db: &PgPool,
    actor: UserId,
    id: RegionUnitId,
) -> Result<Outcome<RegionUnit>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let unit = lock(&mut tx, id).await?;
    if !unit.is_active {
        return unchanged(tx, &unit).await;
    }
    let active_children = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM region_units WHERE parent_id = $1 AND is_active
           ) AS "active!""#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("checking the children")?;
    if active_children {
        return Err(ApiError::Conflict("region_unit_has_active_children"));
    }
    let held = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM positions p
               JOIN tenures t ON t.position_id = p.id AND t.ends_on IS NULL
               WHERE p.hamlet_id = $1 AND p.is_active
           ) AS "held!""#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("checking the head Position")?;
    if held {
        return Err(ApiError::Conflict("position_has_active_tenure"));
    }
    // A save holds its RT `FOR SHARE`, so under this lock none is unseen.
    let lived_in = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM families f
               JOIN residents r ON r.family_id = f.id AND r.state = 'active'
               WHERE f.rt_id = $1
           ) AS "lived_in!""#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("checking the Families")?;
    if lived_in {
        return Err(ApiError::Conflict("region_unit_has_families"));
    }
    set_active(tx, actor, unit, false).await
}

/// Reactivate a unit whose parent is active.
///
/// # Errors
/// 404 `region_unit_not_found`; 409 `region_parent_inactive`.
pub async fn reactivate(
    db: &PgPool,
    actor: UserId,
    id: RegionUnitId,
) -> Result<Outcome<RegionUnit>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let unit = lock(&mut tx, id).await?;
    if unit.is_active {
        return unchanged(tx, &unit).await;
    }
    if let Some(parent) = unit.parent_id {
        // Shared, so the parent cannot be deactivated meanwhile.
        let active = sqlx::query_scalar!(
            "SELECT is_active FROM region_units WHERE id = $1 FOR SHARE",
            parent
        )
        .fetch_one(&mut *tx)
        .await
        .context("reading the parent")?;
        if !active {
            return Err(ApiError::Conflict("region_parent_inactive"));
        }
    }
    set_active(tx, actor, unit, true).await
}

/// The unit as it stands, for a write that changed nothing.
async fn unchanged(
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    unit: &Row,
) -> Result<Outcome<RegionUnit>, ApiError> {
    tx.commit().await.context("ending the region transaction")?;
    Ok(Outcome::Unchanged(unit.unit()?))
}

async fn set_active(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    actor: UserId,
    unit: Row,
    active: bool,
) -> Result<Outcome<RegionUnit>, ApiError> {
    sqlx::query!(
        "UPDATE region_units SET is_active = $2 WHERE id = $1",
        unit.id,
        active
    )
    .execute(&mut *tx)
    .await
    .context("changing the activity")?;
    let label = unit.label()?;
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
            object_id: unit.id.to_string(),
            summary: format!("{verb} {label}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the region unit")?;
    let mut shown = unit.unit()?;
    shown.is_active = active;
    Ok(Outcome::Changed {
        value: shown,
        purge_job: Some(job),
    })
}

/// Delete a unit nothing uses. An RT that a Family ever used after the lock is
/// kept, because the changes tell where the Family was (D-72).
///
/// # Errors
/// 404 `region_unit_not_found`; 409 `region_unit_in_use`.
pub async fn delete(db: &PgPool, actor: UserId, id: RegionUnitId) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let unit = lock(&mut tx, id).await?;
    let used = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM region_units WHERE parent_id = $1
           ) OR EXISTS (
               SELECT 1 FROM positions WHERE hamlet_id = $1
           ) OR EXISTS (
               SELECT 1 FROM families WHERE rt_id = $1
           ) OR EXISTS (
               SELECT 1 FROM population_change_families WHERE $1 IN (rt_before, rt_after)
           ) AS "used!""#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("checking the unit is unused")?;
    if used {
        return Err(ApiError::Conflict("region_unit_in_use"));
    }
    sqlx::query!("DELETE FROM region_units WHERE id = $1", id.0)
        .execute(&mut *tx)
        .await
        .context("deleting the region unit")?;
    let label = unit.label()?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Deleted {label}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// Put the Hamlets in the submitted order.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current Hamlets.
pub async fn reorder_hamlets(db: &PgPool, actor: UserId, ids: &[Uuid]) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    has_rw(&mut tx, true).await?;
    let current = sqlx::query_scalar!(
        "SELECT id FROM region_units WHERE level = 'hamlet' ORDER BY position, id"
    )
    .fetch_all(&mut *tx)
    .await
    .context("reading the hamlets")?;
    ordering::check_order(ids, &current)?;
    let positions: Vec<i32> = (1..).take(ids.len()).collect();
    sqlx::query!(
        "UPDATE region_units SET position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE region_units.id = t.id",
        ids,
        &positions,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the hamlets")?;
    writes::record_reorder(&mut tx, actor, OBJECT_TYPE, "Hamlets").await?;
    let job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(job)
}
