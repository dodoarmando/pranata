//! How far each RT is with its first data (D-84), and the tick that it was
//! checked on paper (D-77).

use super::summaries::{CHECKED_RT, CLEARED_RT_CHECK};
use anyhow::Context;
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Place, access::Mode, families::snapshot, numbers::Number16, places, state};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{FamilyId, RegionUnitId, UserId},
};

/// How many lack it. The first two block the lock (D-78).
#[derive(Debug, Serialize, ToSchema)]
pub struct Missing {
    /// Residents.
    pub birth_date: i64,
    /// Residents.
    pub citizenship: i64,
    /// Residents.
    pub nik: i64,
    /// Families.
    pub card_number: i64,
    /// Residents.
    pub marital_status: i64,
}

/// One RT. Only Families with someone living in the Village count, and only
/// those people.
#[derive(Debug, Serialize, ToSchema)]
pub struct RtProgress {
    pub place: Place,
    pub families: i64,
    pub residents: i64,
    pub missing: Missing,
    /// `null` while it is not ticked.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub checked_at: Option<OffsetDateTime>,
    /// A Family of this RT was added, changed or removed after the tick.
    pub changed_since_check: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Progress {
    /// Every active RT, by Hamlet, RW and RT.
    pub rts: Vec<RtProgress>,
    pub families: i64,
    pub residents: i64,
}

/// A Family in a list, its card number masked (D-68).
#[derive(Debug, Serialize, ToSchema)]
pub struct FamilyRow {
    pub id: FamilyId,
    /// `null` when nobody active is recorded as its head.
    pub head_name: Option<String>,
    pub place: Place,
    pub address: Option<String>,
    pub card_number_masked: Option<String>,
    /// How many living in the Village.
    pub members: i64,
    /// Changed after its RT was ticked.
    pub changed_since_check: bool,
    /// Whose name matched a search best, unless it is the head's; `null` in
    /// other lists.
    pub matched_member: Option<String>,
}

/// How far every active RT is.
///
/// # Errors
/// Fails when the query fails.
pub async fn progress(db: &PgPool) -> anyhow::Result<Progress> {
    // One statement, so the counts and the ticks are of one moment.
    let rows = sqlx::query!(
        r#"SELECT rt.id AS rt_id, rt.number AS "rt!", rw.id AS "rw_id?",
                  rw.number AS "rw?", h.id AS hamlet_id, h.name AS "hamlet!",
                  count(DISTINCT f.id) AS "families!", count(r.id) AS "residents!",
                  count(r.id) FILTER (WHERE r.birth_date IS NULL) AS "no_birth_date!",
                  count(r.id) FILTER (WHERE r.citizenship IS NULL) AS "no_citizenship!",
                  count(r.id) FILTER (WHERE r.nik IS NULL) AS "no_nik!",
                  count(DISTINCT f.id) FILTER (WHERE f.card_number IS NULL)
                      AS "no_card_number!",
                  count(r.id) FILTER (WHERE r.marital_status IS NULL) AS "no_marital_status!",
                  c.checked_at AS "checked_at?",
                  c.changed_at IS NOT NULL AS "changed!"
           FROM region_units rt
           LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
           JOIN region_units h ON h.id = COALESCE(rw.parent_id, rt.parent_id)
           LEFT JOIN (families f
                      JOIN residents r ON r.family_id = f.id AND r.state = 'active')
               ON f.rt_id = rt.id
           LEFT JOIN rt_checks c ON c.rt_id = rt.id
           WHERE rt.level = 'rt' AND rt.is_active
           GROUP BY rt.id, rw.id, h.id, c.rt_id
           ORDER BY h.position, h.id, rw.number, rt.number"#
    )
    .fetch_all(db)
    .await
    .context("counting the progress per RT")?;
    let rts: Vec<RtProgress> = rows
        .into_iter()
        .map(|row| RtProgress {
            place: Place {
                rt_id: row.rt_id,
                rt: row.rt,
                rw_id: row.rw_id,
                rw: row.rw,
                hamlet_id: row.hamlet_id,
                hamlet: row.hamlet,
            },
            families: row.families,
            residents: row.residents,
            missing: Missing {
                birth_date: row.no_birth_date,
                citizenship: row.no_citizenship,
                nik: row.no_nik,
                card_number: row.no_card_number,
                marital_status: row.no_marital_status,
            },
            checked_at: row.checked_at,
            changed_since_check: row.changed,
        })
        .collect();
    Ok(Progress {
        families: rts.iter().map(|rt| rt.families).sum(),
        residents: rts.iter().map(|rt| rt.residents).sum(),
        rts,
    })
}

/// The place of the RT `rt`.
///
/// # Errors
/// 404 `region_unit_not_found` when the id is no RT.
pub(super) async fn rt_place(conn: &mut PgConnection, rt: RegionUnitId) -> Result<Place, ApiError> {
    places(conn, &[rt.0])
        .await?
        .remove(&rt.0)
        .ok_or(ApiError::NotFound("region_unit_not_found"))
}

/// The Families of one RT, by address and then head's name, which is how the
/// Check List has them too. House 7 comes before house 10.
///
/// # Errors
/// 404 `region_unit_not_found`.
pub async fn families_of(db: &PgPool, rt: RegionUnitId) -> Result<Vec<FamilyRow>, ApiError> {
    let mut tx = snapshot(db).await?;
    let place = rt_place(&mut tx, rt).await?;
    rows_of(&mut tx, &place).await
}

/// As [`families_of`], in the caller's transaction.
pub(super) async fn rows_of(
    conn: &mut PgConnection,
    place: &Place,
) -> Result<Vec<FamilyRow>, ApiError> {
    let families = sqlx::query_scalar!(
        "SELECT f.id FROM families f
         LEFT JOIN residents head
             ON head.family_id = f.id AND head.relationship = 'head' AND head.state = 'active'
         WHERE f.rt_id = $1
         ORDER BY lower(f.address) COLLATE natural_order, lower(head.name), f.id",
        place.rt_id
    )
    .fetch_all(&mut *conn)
    .await
    .context("listing the families of an RT")?;
    Ok(family_rows(conn, &families).await?)
}

/// `families` as lists show them, in the order given. One where nobody lives
/// is left out.
///
/// # Errors
/// Fails when a query fails.
pub(super) async fn family_rows(
    conn: &mut PgConnection,
    families: &[Uuid],
) -> anyhow::Result<Vec<FamilyRow>> {
    let rows = sqlx::query!(
        r#"SELECT f.id, f.rt_id, f.address, f.card_number,
                  max(r.name) FILTER (WHERE r.relationship = 'head') AS head_name,
                  count(*) AS "members!",
                  COALESCE(f.updated_at > c.checked_at, false) AS "changed!"
           FROM families f
           JOIN residents r ON r.family_id = f.id AND r.state = 'active'
           LEFT JOIN rt_checks c ON c.rt_id = f.rt_id
           WHERE f.id = ANY($1)
           GROUP BY f.id, c.checked_at
           ORDER BY array_position($1, f.id)"#,
        families
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the families of a list")?;
    let rts: Vec<Uuid> = rows.iter().map(|row| row.rt_id).collect();
    let places = places(conn, &rts).await?;
    rows.into_iter()
        .map(|row| {
            Ok(FamilyRow {
                id: FamilyId(row.id),
                head_name: row.head_name,
                place: places
                    .get(&row.rt_id)
                    .cloned()
                    .context("a Family's RT has no place")?,
                address: row.address,
                card_number_masked: row
                    .card_number
                    .as_deref()
                    .and_then(Number16::parse)
                    .map(|number| number.masked()),
                members: row.members,
                changed_since_check: row.changed,
                matched_member: None,
            })
        })
        .collect()
}

/// Tick the RT as checked on paper, which also forgets what changed before,
/// or take the tick back.
///
/// The tick waits for every save that is running on this RT: one that
/// committed after it, having found no tick to mark, would go unseen. So it
/// holds the RT, which a save into the RT holds too, and then its Families,
/// in the order of [`families`](super::families)' writers.
///
/// # Errors
/// 404 `region_unit_not_found`; 409 `rt_without_families` or
/// `population_locked`; 403 `resident_data_mode_mismatch`.
pub async fn set_check(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    rt: RegionUnitId,
    checked: bool,
) -> Result<(), ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    sqlx::query_scalar!(
        "SELECT id FROM region_units WHERE id = $1 AND level = 'rt' FOR NO KEY UPDATE",
        rt.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("locking the RT")?
    .ok_or(ApiError::NotFound("region_unit_not_found"))?;
    let summary = if checked {
        sqlx::query_scalar!(
            "SELECT id FROM families WHERE rt_id = $1 ORDER BY id FOR UPDATE",
            rt.0
        )
        .fetch_all(&mut *tx)
        .await
        .context("locking the families of the RT")?;
        let lived_in = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM families f
                   JOIN residents r ON r.family_id = f.id AND r.state = 'active'
                   WHERE f.rt_id = $1) AS "lived_in!""#,
            rt.0
        )
        .fetch_one(&mut *tx)
        .await
        .context("looking for families in the RT")?;
        if !lived_in {
            return Err(ApiError::Conflict("rt_without_families"));
        }
        // The database's clock, which also dates a Family's `updated_at`.
        sqlx::query!(
            "INSERT INTO rt_checks (rt_id, checked_at, checked_by)
             VALUES ($1, clock_timestamp(), $2)
             ON CONFLICT (rt_id) DO UPDATE
             SET checked_at = excluded.checked_at, checked_by = excluded.checked_by,
                 changed_at = NULL",
            rt.0,
            actor.0
        )
        .execute(&mut *tx)
        .await
        .context("ticking the RT")?;
        CHECKED_RT
    } else {
        let cleared = sqlx::query!("DELETE FROM rt_checks WHERE rt_id = $1", rt.0)
            .execute(&mut *tx)
            .await
            .context("taking the tick back")?;
        if cleared.rows_affected() == 0 {
            return Ok(());
        }
        CLEARED_RT_CHECK
    };
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "rt_check",
            object_id: rt.0.to_string(),
            summary: summary.text().to_owned(),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    tx.commit().await.context("committing the tick")?;
    Ok(())
}

/// Say that Families of these RTs changed. Every write of a Family before the
/// lock calls it, in its transaction, once it holds what it writes. After it a
/// correction still does, because the lock may be undone; the first dated change
/// ends that, and then the ticks have done their work.
///
/// # Errors
/// Fails when a query fails.
pub async fn touch_rt(conn: &mut PgConnection, rts: &[Uuid]) -> anyhow::Result<()> {
    // One at a time and by id, so two writes that touch the same two RTs
    // cannot wait for each other.
    let mut rts = rts.to_vec();
    rts.sort_unstable();
    rts.dedup();
    for rt in rts {
        sqlx::query!(
            "UPDATE rt_checks SET changed_at = clock_timestamp() WHERE rt_id = $1",
            rt
        )
        .execute(&mut *conn)
        .await
        .context("marking the RT as changed")?;
    }
    Ok(())
}
