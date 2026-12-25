//! The `APBDes` Summary: the public summary of a fiscal year's village budget
//! (D-27). A year has versions (number 1 the initial `APBDes`, every later
//! number an amendment) and, per semester, a cumulative realisation. Amounts
//! are whole rupiah; totals and percentages are computed. Live when saved, no
//! workflow. Every write holds its change, Audit Entry and purge job in one
//! transaction, behind the Village lock and an advisory lock on the year.

mod public;
mod store;
mod types;

pub mod amounts;
pub mod compute;

pub use self::{
    public::public,
    store::{get, list, parse_semester, parse_year},
    types::*,
};

use anyhow::Context;
use sqlx::PgPool;

use self::store::{
    check_not_after, check_not_before, check_year_of_date, checked, insert_realisation,
    insert_version, iso, lock_year, realisations_of, tracked, update_realisation,
    version_not_found, version_of, versions_where, year_in, year_not_found,
};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{ApbdesVersionId, UserId},
    writes::{self, Outcome, enqueue_purge, lock_village},
};

const VERSION_TYPE: &str = "apbdes_version";
const REALISATION_TYPE: &str = "apbdes_realisation";

/// The fiscal years the tables accept.
pub const YEARS: std::ops::RangeInclusive<i16> = 2000..=2100;

/// Add the next version of a year: number 1 is the initial `APBDes`, every
/// later number an amendment. Earlier versions are kept.
///
/// # Errors
/// 422 `validation_failed` (field `adopted_on`, codes `invalid`,
/// `adopted_on_outside_year`, `adopted_before_previous`; fields
/// `amounts.{group}.{line}`, codes `amount_not_whole`, `amount_negative`,
/// `amount_too_large`); 404 `village_not_initialized`.
pub async fn create_version(
    db: &PgPool,
    actor: UserId,
    year: i16,
    input: &NewApbdesVersion,
) -> Result<(ApbdesVersion, i64), ApiError> {
    let fields = checked(&input.adopted_on, &input.amounts)?;
    check_year_of_date(year, fields.adopted_on)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    lock_year(&mut tx, year).await?;
    let previous = versions_where(&mut tx, Some(year), None).await?;
    check_not_before(previous.last().map(|row| row.adopted_on), fields.adopted_on)?;
    let number = previous.last().map_or(1, |row| row.number + 1);
    let id = insert_version(&mut tx, year, number, fields.adopted_on, &fields.amounts).await?;
    let created = versions_where(&mut tx, None, Some(id))
        .await?
        .pop()
        .map(version_of)
        .context("reading the new apbdes version")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: VERSION_TYPE,
            object_id: id.to_string(),
            summary: format!("Created APBDes {year} version {number}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the apbdes version")?;
    Ok((created, job))
}

/// Correct a version's date and amounts.
///
/// # Errors
/// 422 `validation_failed` as for [`create_version`], and field `adopted_on`, code
/// `adopted_after_next` when the date follows the next version's; 404
/// `apbdes_version_not_found`; 409 `stale_write`.
pub async fn update_version(
    db: &PgPool,
    actor: UserId,
    id: ApbdesVersionId,
    input: &ApbdesVersionUpdate,
) -> Result<Outcome<ApbdesVersion>, ApiError> {
    let fields = checked(&input.adopted_on, &input.amounts)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let row = versions_where(&mut tx, None, Some(id.0))
        .await?
        .pop()
        .ok_or_else(version_not_found)?;
    let year = row.year;
    lock_year(&mut tx, year).await?;
    // Re-read under the year's lock.
    let siblings = versions_where(&mut tx, Some(year), None).await?;
    let position = siblings
        .iter()
        .position(|sibling| sibling.id == id.0)
        .ok_or_else(version_not_found)?;
    let before = version_of(siblings[position]);
    check_year_of_date(year, fields.adopted_on)?;
    let previous = position
        .checked_sub(1)
        .and_then(|index| siblings.get(index))
        .map(|row| row.adopted_on);
    check_not_before(previous, fields.adopted_on)?;
    let next = siblings.get(position + 1).map(|row| row.adopted_on);
    check_not_after(next, fields.adopted_on)?;
    if before.updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    let changes = audit::diff(
        &tracked(Some(before.adopted_on.clone()), &before.amounts),
        &tracked(Some(iso(fields.adopted_on)), &fields.amounts),
    );
    if changes.is_empty() {
        return writes::unchanged(tx, before).await;
    }
    let v = fields.amounts.values();
    sqlx::query!(
        "UPDATE apbdes_versions SET
             adopted_on = $2,
             income_pad = $3, income_dana_desa = $4, income_tax_share = $5, income_add = $6,
             income_province_aid = $7, income_regency_aid = $8, income_other = $9,
             spending_governance = $10, spending_development = $11, spending_community = $12,
             spending_empowerment = $13, spending_emergency = $14,
             financing_receipts = $15, financing_expenditures = $16,
             updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        fields.adopted_on,
        v[0],
        v[1],
        v[2],
        v[3],
        v[4],
        v[5],
        v[6],
        v[7],
        v[8],
        v[9],
        v[10],
        v[11],
        v[12],
        v[13],
    )
    .execute(&mut *tx)
    .await
    .context("updating the apbdes version")?;
    let after = versions_where(&mut tx, None, Some(id.0))
        .await?
        .pop()
        .map(version_of)
        .context("reading the apbdes version")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: VERSION_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated APBDes {year} version {}", after.number),
            changes,
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the apbdes version")?;
    Ok(Outcome::Changed {
        value: after,
        purge_job: Some(job),
    })
}

/// Delete the latest version of a year. The last version of a year takes the
/// year's realisations with it.
///
/// # Errors
/// 404 `apbdes_version_not_found`; 409 `version_not_latest`.
pub async fn delete_version(
    db: &PgPool,
    actor: UserId,
    id: ApbdesVersionId,
) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let year = versions_where(&mut tx, None, Some(id.0))
        .await?
        .pop()
        .ok_or_else(version_not_found)?
        .year;
    lock_year(&mut tx, year).await?;
    let siblings = versions_where(&mut tx, Some(year), None).await?;
    let latest = siblings.last().ok_or_else(version_not_found)?;
    if latest.id != id.0 {
        return Err(ApiError::Conflict("version_not_latest"));
    }
    let number = latest.number;
    sqlx::query!("DELETE FROM apbdes_versions WHERE id = $1", id.0)
        .execute(&mut *tx)
        .await
        .context("deleting the apbdes version")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: VERSION_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Deleted APBDes {year} version {number}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    if siblings.len() == 1 {
        let semesters = sqlx::query_scalar!(
            "DELETE FROM apbdes_realisations WHERE fiscal_year = $1 RETURNING semester",
            year
        )
        .fetch_all(&mut *tx)
        .await
        .context("deleting the realisations of the year")?;
        for semester in semesters {
            audit::record(
                &mut tx,
                NewAuditEntry {
                    actor: Some(actor),
                    action: AuditAction::Delete,
                    object_type: REALISATION_TYPE,
                    object_id: format!("{year}-{semester}"),
                    summary: format!("Deleted APBDes {year} realisation of semester {semester}"),
                    changes: Vec::new(),
                    residents: &[],
                },
            )
            .await?;
        }
    }
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// Save the cumulative realisation of a semester, compared with the latest
/// version. Answers the whole year, warnings included.
///
/// # Errors
/// 422 `validation_failed` (fields `amounts.{group}.{line}`); 409
/// `apbdes_no_version` or `stale_write`.
pub async fn put_realisation(
    db: &PgPool,
    actor: UserId,
    year: i16,
    semester: i16,
    input: &ApbdesRealisationInput,
) -> Result<Outcome<ApbdesYear>, ApiError> {
    let amounts = input
        .amounts
        .validate("amounts")
        .map_err(ApiError::Validation)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    lock_year(&mut tx, year).await?;
    if year_in(&mut tx, year).await?.is_none() {
        return Err(ApiError::Conflict("apbdes_no_version"));
    }
    let existing = realisations_of(&mut tx, year)
        .await?
        .into_iter()
        .find(|real| real.semester == semester);
    let v = amounts.values();
    let (action, changes) = match (&existing, input.updated_at) {
        (None, None) => {
            insert_realisation(&mut tx, year, semester, &v).await?;
            (AuditAction::Create, Vec::new())
        }
        (Some(current), Some(at)) if current.updated_at == at => {
            let changes = audit::diff(&tracked(None, &current.amounts), &tracked(None, &amounts));
            if changes.is_empty() {
                let current = year_in(&mut tx, year).await?.ok_or_else(year_not_found)?;
                return writes::unchanged(tx, current).await;
            }
            update_realisation(&mut tx, year, semester, &v).await?;
            (AuditAction::Update, changes)
        }
        _ => return Err(ApiError::Conflict("stale_write")),
    };
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: REALISATION_TYPE,
            object_id: format!("{year}-{semester}"),
            summary: format!("Saved APBDes {year} realisation of semester {semester}"),
            changes,
            residents: &[],
        },
    )
    .await?;
    let saved = year_in(&mut tx, year).await?.ok_or_else(year_not_found)?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the realisation")?;
    Ok(Outcome::Changed {
        value: saved,
        purge_job: Some(job),
    })
}

/// Delete the realisation of a semester.
///
/// # Errors
/// 404 `apbdes_realisation_not_found`.
pub async fn delete_realisation(
    db: &PgPool,
    actor: UserId,
    year: i16,
    semester: i16,
) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    lock_year(&mut tx, year).await?;
    sqlx::query_scalar!(
        "DELETE FROM apbdes_realisations WHERE fiscal_year = $1 AND semester = $2
         RETURNING semester",
        year,
        semester
    )
    .fetch_optional(&mut *tx)
    .await
    .context("deleting the apbdes realisation")?
    .ok_or(ApiError::NotFound("apbdes_realisation_not_found"))?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: REALISATION_TYPE,
            object_id: format!("{year}-{semester}"),
            summary: format!("Deleted APBDes {year} realisation of semester {semester}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}
