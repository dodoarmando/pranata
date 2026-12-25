//! Tenures: who holds which Position, and when (D-21, D-22, D-35). A Position
//! has at most one active Tenure (`ends_on IS NULL`), Tenures are never
//! deleted, and every write holds its change, Audit Entry and cache purge job
//! in one transaction and returns the job's id.
//!
//! Writers lock in this order, as Region writers do: the village row, the
//! Hamlet row of a Hamlet head, then the Position, so a Hamlet cannot be
//! deactivated while a Tenure is being recorded on its head.

use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    OfficialRef, TenureKind, TenureSummary, invalid, iso_date, iso_date_opt,
    positions::{PositionKind, position_title},
};
use crate::writes::{Outcome, enqueue_purge};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{OfficialId, PositionId, TenureId, UserId},
    institutions::{self, PublicInstitution},
    media::{self, MediaRef},
};

const OBJECT_TYPE: &str = "tenure";
const DECREE_MAX: usize = 100;

/// The Position of a Tenure.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct PositionRef {
    pub id: PositionId,
    pub title: String,
    pub kind: PositionKind,
}

/// A Tenure with its Position and Official.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TenureDetail {
    pub id: TenureId,
    pub position: PositionRef,
    pub official: OfficialRef,
    pub kind: TenureKind,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
    /// Null while the Tenure is active.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub ends_on: Option<Date>,
    pub decree_number: Option<String>,
}

/// Which Tenures a listing shows.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TenureStatus {
    /// Not yet ended.
    Active,
    /// Ended.
    Ended,
}

impl TenureStatus {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Ended => "ended",
        }
    }
}

/// A new Tenure. Dates are `YYYY-MM-DD`, in the Village time zone.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTenure {
    pub position_id: Uuid,
    pub official_id: Uuid,
    pub kind: TenureKind,
    /// Not after today.
    pub starts_on: String,
    /// `null` for a Tenure that is still running; otherwise not after today
    /// and not before `starts_on`.
    pub ends_on: Option<String>,
    /// Trimmed, at most 100 characters; empty or `null` for none.
    pub decree_number: Option<String>,
}

/// A correction of a Tenure; a missing field is left as it is.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TenureUpdate {
    pub kind: Option<TenureKind>,
    pub starts_on: Option<String>,
    /// A date, and only on a Tenure that has already ended; `null` reopens an
    /// ended Tenure, under the checks of a new one.
    #[serde(default, deserialize_with = "crate::writes::present")]
    #[schema(value_type = Option<String>, nullable)]
    pub ends_on: Option<Option<String>>,
    /// Trimmed, at most 100 characters; an empty text clears the number.
    pub decree_number: Option<String>,
}

/// When a Tenure ends.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TenureEnd {
    /// Not after today and not before the Tenure started.
    pub ends_on: String,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    kind: TenureKind,
    starts_on: String,
    ends_on: Option<String>,
    decree_number: Option<String>,
}

impl Tracked {
    fn of(row: &Stored) -> Self {
        Self {
            kind: row.kind,
            starts_on: iso(row.starts_on),
            ends_on: row.ends_on.map(iso),
            decree_number: row.decree_number.clone(),
        }
    }
}

fn iso(date: Date) -> String {
    date.format(&Iso8601::DATE).unwrap_or_default()
}

fn parse_date(field: &str, text: &str, today: Date) -> Result<Date, ApiError> {
    let date = Date::parse(text.trim(), &Iso8601::DATE).map_err(|_| invalid(field, "invalid"))?;
    if date > today {
        return Err(invalid(field, "date_in_future"));
    }
    Ok(date)
}

fn decree(text: Option<&str>) -> Result<Option<String>, ApiError> {
    let text = text.map(str::trim).filter(|text| !text.is_empty());
    if text.is_some_and(|text| text.chars().count() > DECREE_MAX) {
        return Err(invalid("decree_number", "text_too_long"));
    }
    Ok(text.map(str::to_owned))
}

fn check_range(starts_on: Date, ends_on: Option<Date>) -> Result<(), ApiError> {
    if ends_on.is_some_and(|ends_on| ends_on < starts_on) {
        return Err(invalid("ends_on", "range_invalid"));
    }
    Ok(())
}

fn not_found() -> ApiError {
    ApiError::NotFound("tenure_not_found")
}

/// Map the unique violation of the one-active rule to the problem it means.
fn one_active(error: sqlx::Error) -> ApiError {
    let violated = error.as_database_error().is_some_and(|error| {
        error.is_unique_violation() && error.constraint() == Some("tenures_one_active_per_position")
    });
    if violated {
        ApiError::Conflict("position_has_active_tenure")
    } else {
        ApiError::from(error)
    }
}

struct DetailRow {
    id: Uuid,
    position_id: Uuid,
    position_kind: String,
    position_name: Option<String>,
    hamlet_name: Option<String>,
    hamlet_term: String,
    kind: String,
    starts_on: Date,
    ends_on: Option<Date>,
    decree_number: Option<String>,
    official_id: Uuid,
    official_name: String,
    nipd: Option<String>,
    photo_asset_id: Option<Uuid>,
}

/// Tenures of one Position kind, in the order the screens list them: active
/// ones in Position order, then ended ones by end date, latest first.
async fn rows(
    conn: &mut PgConnection,
    id: Option<Uuid>,
    status: Option<TenureStatus>,
    position_kind: Option<&str>,
) -> Result<Vec<DetailRow>, ApiError> {
    Ok(sqlx::query_as!(
        DetailRow,
        r#"SELECT t.id, t.position_id, p.kind AS position_kind, p.name AS position_name,
                  h.name AS "hamlet_name?", v.hamlet_term, t.kind, t.starts_on, t.ends_on,
                  t.decree_number, o.id AS official_id, o.name AS official_name, o.nipd,
                  o.photo_asset_id
           FROM tenures t
           JOIN positions p ON p.id = t.position_id
           LEFT JOIN region_units h ON h.id = p.hamlet_id
           JOIN officials o ON o.id = t.official_id
           JOIN village v ON v.id = 1
           WHERE ($1::uuid IS NULL OR t.id = $1)
             AND ($2::text IS NULL OR ($2 = 'active') = (t.ends_on IS NULL))
             AND ($3::text IS NULL OR p.kind = $3)
           ORDER BY (t.ends_on IS NOT NULL),
                    CASE WHEN t.ends_on IS NULL THEN p.position END,
                    t.ends_on DESC, t.starts_on DESC, t.id"#,
        id,
        status.map(TenureStatus::as_str),
        position_kind,
    )
    .fetch_all(conn)
    .await
    .context("reading the Tenures")?)
}

async fn details(db: &PgPool, rows: Vec<DetailRow>) -> Result<Vec<TenureDetail>, ApiError> {
    let photos: Vec<Uuid> = rows.iter().filter_map(|row| row.photo_asset_id).collect();
    let refs = media::refs(db, &photos).await?;
    Ok(rows
        .into_iter()
        .map(|row| -> anyhow::Result<TenureDetail> {
            let kind = PositionKind::from_db(&row.position_kind)?;
            let title = position_title(
                kind,
                row.position_name.as_deref(),
                row.hamlet_name.as_deref(),
                &row.hamlet_term,
            );
            Ok(TenureDetail {
                id: TenureId(row.id),
                position: PositionRef {
                    id: PositionId(row.position_id),
                    title,
                    kind,
                },
                official: OfficialRef {
                    id: OfficialId(row.official_id),
                    name: row.official_name,
                    nipd: row.nipd,
                    photo: row.photo_asset_id.and_then(|id| refs.get(&id).cloned()),
                },
                kind: TenureKind::from_db(&row.kind)?,
                starts_on: row.starts_on,
                ends_on: row.ends_on,
                decree_number: row.decree_number,
            })
        })
        .collect::<anyhow::Result<_>>()?)
}

async fn detail(db: &PgPool, id: Uuid) -> Result<TenureDetail, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let found = rows(&mut conn, Some(id), None, None).await?;
    drop(conn);
    details(db, found)
        .await?
        .pop()
        .ok_or_else(|| anyhow::anyhow!("a written Tenure was not found").into())
}

/// Tenures, active ones in Position order and ended ones by end date, latest
/// first; every Tenure when `status` is `None`.
///
/// # Errors
/// Fails when a query fails.
pub async fn list(
    db: &PgPool,
    status: Option<TenureStatus>,
) -> Result<Vec<TenureDetail>, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let found = rows(&mut conn, None, status, None).await?;
    drop(conn);
    details(db, found).await
}

/// The active Tenure of each of `positions`, by Position id.
async fn current(
    db: &PgPool,
    positions: &[Uuid],
) -> Result<HashMap<Uuid, TenureSummary>, ApiError> {
    let rows = sqlx::query!(
        "SELECT t.position_id, t.id, t.kind, t.starts_on, o.id AS official_id, o.name, o.nipd,
                o.photo_asset_id
         FROM tenures t
         JOIN officials o ON o.id = t.official_id
         WHERE t.ends_on IS NULL AND t.position_id = ANY($1)",
        positions,
    )
    .fetch_all(db)
    .await
    .context("reading the current Tenures")?;
    let photos: Vec<Uuid> = rows.iter().filter_map(|row| row.photo_asset_id).collect();
    let refs = media::refs(db, &photos).await?;
    Ok(rows
        .into_iter()
        .map(|row| -> anyhow::Result<_> {
            let summary = TenureSummary {
                id: TenureId(row.id),
                official: OfficialRef {
                    id: OfficialId(row.official_id),
                    name: row.name,
                    nipd: row.nipd,
                    photo: row.photo_asset_id.and_then(|id| refs.get(&id).cloned()),
                },
                kind: TenureKind::from_db(&row.kind)?,
                starts_on: row.starts_on,
            };
            Ok((row.position_id, summary))
        })
        .collect::<anyhow::Result<_>>()?)
}

/// The titles of the Positions each Official holds now, in Position order.
pub(crate) async fn held_titles(db: &PgPool) -> Result<HashMap<Uuid, Vec<String>>, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT t.official_id, p.kind AS position_kind, p.name AS position_name,
                  h.name AS "hamlet_name?", v.hamlet_term
           FROM tenures t
           JOIN positions p ON p.id = t.position_id
           LEFT JOIN region_units h ON h.id = p.hamlet_id
           JOIN village v ON v.id = 1
           WHERE t.ends_on IS NULL
           ORDER BY p.position, t.starts_on DESC, t.id"#
    )
    .fetch_all(db)
    .await
    .context("reading the held Positions")?;
    let mut titles: HashMap<Uuid, Vec<String>> = HashMap::new();
    for row in rows {
        let title = position_title(
            PositionKind::from_db(&row.position_kind)?,
            row.position_name.as_deref(),
            row.hamlet_name.as_deref(),
            &row.hamlet_term,
        );
        titles.entry(row.official_id).or_default().push(title);
    }
    Ok(titles)
}

/// The Official who holds each Hamlet's head Position, by Hamlet id.
///
/// # Errors
/// Fails when a query fails.
pub async fn hamlet_heads(db: &PgPool) -> Result<HashMap<Uuid, OfficialRef>, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT p.hamlet_id AS "hamlet_id!", o.id, o.name, o.nipd, o.photo_asset_id
           FROM tenures t
           JOIN positions p ON p.id = t.position_id AND p.kind = 'hamlet_head'
           JOIN officials o ON o.id = t.official_id
           WHERE t.ends_on IS NULL"#
    )
    .fetch_all(db)
    .await
    .context("reading the Hamlet heads")?;
    let photos: Vec<Uuid> = rows.iter().filter_map(|row| row.photo_asset_id).collect();
    let refs = media::refs(db, &photos).await?;
    Ok(rows
        .into_iter()
        .map(|row| {
            (
                row.hamlet_id,
                OfficialRef {
                    id: OfficialId(row.id),
                    name: row.name,
                    nipd: row.nipd,
                    photo: row.photo_asset_id.and_then(|id| refs.get(&id).cloned()),
                },
            )
        })
        .collect())
}

/// Fill in who holds each Position now.
pub(super) async fn with_current(
    db: &PgPool,
    mut positions: Vec<super::positions::PositionDetail>,
) -> Result<Vec<super::positions::PositionDetail>, ApiError> {
    let ids: Vec<Uuid> = positions.iter().map(|position| position.id.0).collect();
    let mut current = current(db, &ids).await?;
    for position in &mut positions {
        position.current = current.remove(&position.id.0);
    }
    Ok(positions)
}

#[derive(Clone)]
struct Stored {
    id: Uuid,
    position_id: Uuid,
    kind: TenureKind,
    starts_on: Date,
    ends_on: Option<Date>,
    decree_number: Option<String>,
}

/// Lock for a write on `position`: the village row, the Hamlet row of a
/// Hamlet head, then the Position, returning whether it is active. A Hamlet
/// head whose Hamlet is inactive counts as inactive.
async fn lock_position(conn: &mut PgConnection, position: Uuid) -> Result<bool, ApiError> {
    sqlx::query_scalar!("SELECT id FROM village WHERE id = 1 FOR SHARE")
        .fetch_optional(&mut *conn)
        .await
        .context("locking the village")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    let hamlet = sqlx::query_scalar!("SELECT hamlet_id FROM positions WHERE id = $1", position)
        .fetch_optional(&mut *conn)
        .await
        .context("reading the Position")?
        .ok_or(ApiError::NotFound("position_not_found"))?;
    let hamlet_active = match hamlet {
        Some(hamlet) => sqlx::query_scalar!(
            "SELECT is_active FROM region_units WHERE id = $1 FOR SHARE",
            hamlet
        )
        .fetch_one(&mut *conn)
        .await
        .context("locking the Hamlet")?,
        None => true,
    };
    let active = sqlx::query_scalar!(
        "SELECT is_active FROM positions WHERE id = $1 FOR UPDATE",
        position
    )
    .fetch_one(conn)
    .await
    .context("locking the Position")?;
    Ok(active && hamlet_active)
}

/// Lock the Position of Tenure `id`, then the Tenure, and read it, with
/// whether its Position is active.
async fn lock_tenure(conn: &mut PgConnection, id: TenureId) -> Result<(Stored, bool), ApiError> {
    let position = sqlx::query_scalar!("SELECT position_id FROM tenures WHERE id = $1", id.0)
        .fetch_optional(&mut *conn)
        .await
        .context("reading the Tenure")?
        .ok_or_else(not_found)?;
    let position_active = lock_position(conn, position).await?;
    let row = sqlx::query!(
        "SELECT id, position_id, kind, starts_on, ends_on, decree_number
         FROM tenures WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_one(conn)
    .await
    .context("locking the Tenure")?;
    let stored = Stored {
        id: row.id,
        position_id: row.position_id,
        kind: TenureKind::from_db(&row.kind)?,
        starts_on: row.starts_on,
        ends_on: row.ends_on,
        decree_number: row.decree_number,
    };
    Ok((stored, position_active))
}

/// The checks of [`create`] for a Tenure that opens again: its Position and
/// Official are active and nobody else holds the Position. The overlap check
/// follows in the caller.
async fn ensure_can_reopen(
    conn: &mut PgConnection,
    tenure: &Stored,
    position_active: bool,
) -> Result<(), ApiError> {
    if !position_active {
        return Err(ApiError::Conflict("position_inactive"));
    }
    let official_active = sqlx::query_scalar!(
        "SELECT o.is_active FROM officials o
         JOIN tenures t ON t.official_id = o.id
         WHERE t.id = $1 FOR SHARE OF o",
        tenure.id
    )
    .fetch_one(&mut *conn)
    .await
    .context("reading the Official")?;
    if !official_active {
        return Err(ApiError::Conflict("official_inactive"));
    }
    let held = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM tenures
               WHERE position_id = $1 AND ends_on IS NULL AND id <> $2
           ) AS "held!""#,
        tenure.position_id,
        tenure.id
    )
    .fetch_one(conn)
    .await
    .context("checking the Tenures")?;
    if held {
        return Err(ApiError::Conflict("position_has_active_tenure"));
    }
    Ok(())
}

/// Another Tenure of the Position that overlaps `starts_on` to `ends_on`, an
/// open end counted as `today`. Two Tenures may share exactly the handover
/// day (a successor starts on the day its predecessor ends), but not start on
/// the same day or share more than that.
async fn overlaps(
    conn: &mut PgConnection,
    position: Uuid,
    except: Option<Uuid>,
    starts_on: Date,
    ends_on: Option<Date>,
    today: Date,
) -> Result<bool, ApiError> {
    Ok(sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM tenures
               WHERE position_id = $1
                 AND ($2::uuid IS NULL OR id <> $2)
                 AND (starts_on = $3
                      OR (starts_on < COALESCE($4::date, $5)
                          AND $3 < COALESCE(ends_on, $5)))
           ) AS "overlaps!""#,
        position,
        except,
        starts_on,
        ends_on,
        today,
    )
    .fetch_one(conn)
    .await
    .context("checking the Tenures for overlap")?)
}

async fn record(
    tx: &mut PgConnection,
    actor: UserId,
    action: AuditAction,
    id: Uuid,
    summary: String,
    changes: Vec<audit::FieldChange>,
) -> Result<(), ApiError> {
    audit::record(
        tx,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary,
            changes,
            residents: &[],
        },
    )
    .await?;
    Ok(())
}

/// Record a Tenure. `today` is the date in the Village time zone. A Hamlet
/// head of an inactive Hamlet is an inactive Position.
///
/// # Errors
/// 422 `validation_failed` (fields `starts_on` and `ends_on`, codes `invalid`,
/// `date_in_future`; field `ends_on`, code `range_invalid`; field
/// `decree_number`, code `text_too_long`); 404 `position_not_found` or
/// `official_not_found`; 409 `position_inactive`, `official_inactive`,
/// `position_has_active_tenure` or `tenure_overlaps`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    today: Date,
    input: NewTenure,
) -> Result<(TenureDetail, i64), ApiError> {
    let starts_on = parse_date("starts_on", &input.starts_on, today)?;
    let ends_on = input
        .ends_on
        .as_deref()
        .map(|text| parse_date("ends_on", text, today))
        .transpose()?;
    check_range(starts_on, ends_on)?;
    let decree_number = decree(input.decree_number.as_deref())?;

    let mut tx = db.begin().await.context("starting transaction")?;
    if !lock_position(&mut tx, input.position_id).await? {
        return Err(ApiError::Conflict("position_inactive"));
    }
    let official = sqlx::query!(
        "SELECT name, is_active FROM officials WHERE id = $1 FOR SHARE",
        input.official_id
    )
    .fetch_optional(&mut *tx)
    .await
    .context("reading the Official")?
    .ok_or(ApiError::NotFound("official_not_found"))?;
    if !official.is_active {
        return Err(ApiError::Conflict("official_inactive"));
    }
    if ends_on.is_none() {
        let held = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM tenures WHERE position_id = $1 AND ends_on IS NULL
               ) AS "held!""#,
            input.position_id
        )
        .fetch_one(&mut *tx)
        .await
        .context("checking the Tenures")?;
        if held {
            return Err(ApiError::Conflict("position_has_active_tenure"));
        }
    }
    if overlaps(&mut tx, input.position_id, None, starts_on, ends_on, today).await? {
        return Err(ApiError::Conflict("tenure_overlaps"));
    }
    let id = sqlx::query_scalar!(
        "INSERT INTO tenures (position_id, official_id, kind, starts_on, ends_on, decree_number)
         VALUES ($1, $2, $3, $4, $5, $6)
         RETURNING id",
        input.position_id,
        input.official_id,
        input.kind.as_str(),
        starts_on,
        ends_on,
        decree_number,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(one_active)?;
    record(
        &mut tx,
        actor,
        AuditAction::Create,
        id,
        format!("Created tenure of {}", official.name),
        Vec::new(),
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the Tenure")?;
    Ok((detail(db, id).await?, job))
}

/// Correct a Tenure, with the checks of [`create`] against the other Tenures
/// of its Position.
///
/// # Errors
/// As [`create`] for the dates, plus 422 on field `ends_on`, code `invalid`,
/// when the Tenure has not ended and the date is not `null`; 404
/// `tenure_not_found`; 409 `position_has_active_tenure` or `tenure_overlaps`,
/// and, when `ends_on` is `null` on an ended Tenure, `position_inactive` or
/// `official_inactive`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    today: Date,
    id: TenureId,
    input: TenureUpdate,
) -> Result<Outcome<TenureDetail>, ApiError> {
    let starts_on = input
        .starts_on
        .as_deref()
        .map(|text| parse_date("starts_on", text, today))
        .transpose()?;
    let ends_on = input
        .ends_on
        .as_ref()
        .map(|ends_on| {
            ends_on
                .as_deref()
                .map(|text| parse_date("ends_on", text, today))
                .transpose()
        })
        .transpose()?;
    let decree_number = input
        .decree_number
        .as_deref()
        .map(|text| decree(Some(text)))
        .transpose()?;

    let mut tx = db.begin().await.context("starting transaction")?;
    let (before, position_active) = lock_tenure(&mut tx, id).await?;
    if matches!(ends_on, Some(Some(_))) && before.ends_on.is_none() {
        return Err(invalid("ends_on", "invalid"));
    }
    let after = Stored {
        kind: input.kind.unwrap_or(before.kind),
        starts_on: starts_on.unwrap_or(before.starts_on),
        ends_on: ends_on.unwrap_or(before.ends_on),
        decree_number: decree_number.unwrap_or_else(|| before.decree_number.clone()),
        ..before.clone()
    };
    check_range(after.starts_on, after.ends_on)?;
    if before.ends_on.is_some() && after.ends_on.is_none() {
        ensure_can_reopen(&mut tx, &after, position_active).await?;
    }
    if overlaps(
        &mut tx,
        after.position_id,
        Some(after.id),
        after.starts_on,
        after.ends_on,
        today,
    )
    .await?
    {
        return Err(ApiError::Conflict("tenure_overlaps"));
    }
    let changes = audit::diff(&Tracked::of(&before), &Tracked::of(&after));
    if changes.is_empty() {
        tx.commit().await.context("ending the Tenure transaction")?;
        return Ok(Outcome::Unchanged(detail(db, id.0).await?));
    }
    write(&mut tx, &after).await?;
    let name = holder(&mut tx, id.0).await?;
    record(
        &mut tx,
        actor,
        AuditAction::Update,
        id.0,
        format!("Updated tenure of {name}"),
        changes,
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the Tenure")?;
    Ok(Outcome::Changed {
        value: detail(db, id.0).await?,
        purge_job: Some(job),
    })
}

/// End an active Tenure.
///
/// # Errors
/// 422 `validation_failed` (field `ends_on`, codes `invalid`,
/// `date_in_future`, `range_invalid`); 404 `tenure_not_found`; 409
/// `tenure_ended`.
pub async fn end(
    db: &PgPool,
    actor: UserId,
    today: Date,
    id: TenureId,
    input: TenureEnd,
) -> Result<(TenureDetail, i64), ApiError> {
    let ends_on = parse_date("ends_on", &input.ends_on, today)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let (before, _) = lock_tenure(&mut tx, id).await?;
    if before.ends_on.is_some() {
        return Err(ApiError::Conflict("tenure_ended"));
    }
    check_range(before.starts_on, Some(ends_on))?;
    let after = Stored {
        ends_on: Some(ends_on),
        ..before.clone()
    };
    write(&mut tx, &after).await?;
    record(
        &mut tx,
        actor,
        AuditAction::Update,
        id.0,
        "Tenure ended".to_owned(),
        audit::diff(&Tracked::of(&before), &Tracked::of(&after)),
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the Tenure")?;
    Ok((detail(db, id.0).await?, job))
}

async fn write(conn: &mut PgConnection, row: &Stored) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE tenures SET kind = $2, starts_on = $3, ends_on = $4, decree_number = $5
         WHERE id = $1",
        row.id,
        row.kind.as_str(),
        row.starts_on,
        row.ends_on,
        row.decree_number,
    )
    .execute(conn)
    .await
    .map_err(one_active)?;
    Ok(())
}

async fn holder(conn: &mut PgConnection, tenure: Uuid) -> Result<String, ApiError> {
    Ok(sqlx::query_scalar!(
        "SELECT o.name FROM tenures t JOIN officials o ON o.id = t.official_id WHERE t.id = $1",
        tenure
    )
    .fetch_one(conn)
    .await
    .context("reading the Official")?)
}

/// The village head Position's active Tenure and, without one, its latest.
#[derive(Debug, Clone, Serialize)]
pub struct VillageHead {
    pub current: Option<TenureDetail>,
    pub last: Option<TenureDetail>,
}

/// The village head now, or else the most recent one (D-24: the Head's
/// Welcome is signed by them).
///
/// # Errors
/// Fails when a query fails.
pub async fn village_head(db: &PgPool) -> anyhow::Result<VillageHead> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let found = rows(&mut conn, None, None, Some("village_head")).await?;
    drop(conn);
    // Active first, then the latest ended one.
    let first = details(db, found).await?.into_iter().next();
    Ok(match first {
        Some(tenure) if tenure.ends_on.is_none() => VillageHead {
            current: Some(tenure),
            last: None,
        },
        last => VillageHead {
            current: None,
            last,
        },
    })
}

/// Who holds a Position, as the public site shows them.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicOfficial {
    pub name: String,
    pub photo: Option<MediaRef>,
}

/// A Position and its holder; a vacant Position has no `official`.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicHolder {
    pub title: String,
    pub kind: Option<TenureKind>,
    pub official: Option<PublicOfficial>,
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub since: Option<Date>,
}

/// A former village head.
#[derive(Debug, Serialize, ToSchema)]
pub struct PastHead {
    pub name: String,
    pub kind: TenureKind,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub ends_on: Date,
}

/// The government page of the public site.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicGovernment {
    /// The village head Position.
    pub head: Option<PublicHolder>,
    /// Every other active Position, in Position order.
    pub officials: Vec<PublicHolder>,
    /// Ended Tenures of the village head Position, newest first.
    pub past_village_heads: Vec<PastHead>,
    /// Bodies outside the government, in the order the Village lists them.
    pub institutions: Vec<PublicInstitution>,
}

/// The public government: holders and vacancies, and the past village heads.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn public(db: &PgPool) -> Result<PublicGovernment, ApiError> {
    let term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_optional(db)
        .await
        .context("reading the Hamlet term")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    let holders = sqlx::query!(
        r#"SELECT p.kind AS position_kind, p.name AS position_name, h.name AS "hamlet_name?",
                  t.kind AS "tenure_kind?", t.starts_on AS "since?",
                  o.name AS "official_name?", o.photo_asset_id
           FROM positions p
           LEFT JOIN region_units h ON h.id = p.hamlet_id
           LEFT JOIN tenures t ON t.position_id = p.id AND t.ends_on IS NULL
           LEFT JOIN officials o ON o.id = t.official_id
           WHERE p.is_active AND (h.id IS NULL OR h.is_active)
           ORDER BY p.position, p.id"#
    )
    .fetch_all(db)
    .await
    .context("reading the Positions")?;
    let past = sqlx::query!(
        r#"SELECT o.name, t.kind, t.starts_on, t.ends_on AS "ends_on!"
           FROM tenures t
           JOIN positions p ON p.id = t.position_id AND p.kind = 'village_head'
           JOIN officials o ON o.id = t.official_id
           WHERE t.ends_on IS NOT NULL
           ORDER BY t.ends_on DESC, t.starts_on DESC, t.id"#
    )
    .fetch_all(db)
    .await
    .context("reading the past village heads")?;
    let photos: Vec<Uuid> = holders
        .iter()
        .filter_map(|row| row.photo_asset_id)
        .collect();
    let refs = media::refs(db, &photos).await?;

    let mut head = None;
    let mut officials = Vec::new();
    for row in holders {
        let kind = PositionKind::from_db(&row.position_kind)?;
        let holder = PublicHolder {
            title: position_title(
                kind,
                row.position_name.as_deref(),
                row.hamlet_name.as_deref(),
                &term,
            ),
            kind: row
                .tenure_kind
                .as_deref()
                .map(TenureKind::from_db)
                .transpose()?,
            official: row.official_name.map(|name| PublicOfficial {
                name,
                photo: row.photo_asset_id.and_then(|id| refs.get(&id).cloned()),
            }),
            since: row.since,
        };
        if kind == PositionKind::VillageHead {
            head = Some(holder);
        } else {
            officials.push(holder);
        }
    }
    Ok(PublicGovernment {
        institutions: institutions::public(db).await?,
        head,
        officials,
        past_village_heads: past
            .into_iter()
            .map(|row| {
                Ok(PastHead {
                    name: row.name,
                    kind: TenureKind::from_db(&row.kind)?,
                    starts_on: row.starts_on,
                    ends_on: row.ends_on,
                })
            })
            .collect::<anyhow::Result<_>>()?,
    })
}
