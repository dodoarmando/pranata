//! Reading and checking: row mapping, queries, validation helpers and the
//! statements the write operations share. Everything here runs in the caller's
//! connection or transaction.

use anyhow::Context;
use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use uuid::Uuid;

use super::{
    YEARS,
    amounts::{Amounts, AmountsInput, LINES},
    compute::{decreases, overruns, totals},
    types::{
        ApbdesRealisation, ApbdesVersion, ApbdesWarning, ApbdesYear, ApbdesYearSummary, VersionRef,
        WarningKind,
    },
};
use crate::{ApiError, FieldError, ids::ApbdesVersionId, writes::invalid};

/// The [`Amounts`] of an sqlx record that selects the fourteen amount columns.
/// The one place the column names meet the storage order of
/// [`Amounts::from_values`]; the statements that write them bind
/// [`Amounts::values`] in the same order.
macro_rules! amounts_of {
    ($r:ident) => {
        Amounts::from_values([
            $r.income_pad,
            $r.income_dana_desa,
            $r.income_tax_share,
            $r.income_add,
            $r.income_province_aid,
            $r.income_regency_aid,
            $r.income_other,
            $r.spending_governance,
            $r.spending_development,
            $r.spending_community,
            $r.spending_empowerment,
            $r.spending_emergency,
            $r.financing_receipts,
            $r.financing_expenditures,
        ])
    };
}

pub(super) fn year_not_found() -> ApiError {
    ApiError::NotFound("apbdes_year_not_found")
}

pub(super) fn version_not_found() -> ApiError {
    ApiError::NotFound("apbdes_version_not_found")
}

pub(super) fn iso(date: Date) -> String {
    date.format(&Iso8601::DATE).unwrap_or_default()
}

/// A year from the path or the query.
///
/// # Errors
/// 422 `validation_failed`, field `year`, code `year_invalid`.
pub fn parse_year(text: &str) -> Result<i16, ApiError> {
    text.trim()
        .parse::<i16>()
        .ok()
        .filter(|year| YEARS.contains(year))
        .ok_or_else(|| ApiError::Validation(vec![invalid("year", "year_invalid")]))
}

/// A semester from the path.
///
/// # Errors
/// 422 `validation_failed`, field `semester`, code `invalid`.
pub fn parse_semester(text: &str) -> Result<i16, ApiError> {
    match text.trim() {
        "1" => Ok(1),
        "2" => Ok(2),
        _ => Err(ApiError::Validation(vec![invalid("semester", "invalid")])),
    }
}

/// The audited fields of a version or a realisation: the date (when it has
/// one) and the fourteen lines, each a top-level field named by its key.
#[derive(Serialize)]
pub(super) struct Tracked {
    #[serde(skip_serializing_if = "Option::is_none")]
    adopted_on: Option<String>,
    #[serde(flatten)]
    lines: std::collections::BTreeMap<&'static str, i64>,
}

pub(super) fn tracked(adopted_on: Option<String>, amounts: &Amounts) -> Tracked {
    Tracked {
        adopted_on,
        lines: amounts.lines().into_iter().collect(),
    }
}

/// A date and amounts, checked.
pub(super) struct Fields {
    pub(super) adopted_on: Date,
    pub(super) amounts: Amounts,
}

/// Parse the date and the amounts of a version, reporting every error.
pub(super) fn checked(adopted_on: &str, amounts: &AmountsInput) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let date = Date::parse(adopted_on.trim(), &Iso8601::DATE).ok();
    if date.is_none() {
        errors.push(invalid("adopted_on", "invalid"));
    }
    let amounts = amounts
        .validate("amounts")
        .map_err(|found| errors.extend(found))
        .ok();
    match (date, amounts) {
        (Some(adopted_on), Some(amounts)) if errors.is_empty() => Ok(Fields {
            adopted_on,
            amounts,
        }),
        _ => Err(ApiError::Validation(errors)),
    }
}

/// The date must fall in the fiscal year or the year before.
pub(super) fn check_year_of_date(year: i16, adopted_on: Date) -> Result<(), ApiError> {
    let adopted = adopted_on.year();
    if adopted == i32::from(year) || adopted == i32::from(year) - 1 {
        Ok(())
    } else {
        Err(ApiError::Validation(vec![invalid(
            "adopted_on",
            "adopted_on_outside_year",
        )]))
    }
}

pub(super) fn check_not_after(next: Option<Date>, adopted_on: Date) -> Result<(), ApiError> {
    if next.is_some_and(|next| adopted_on > next) {
        return Err(ApiError::Validation(vec![invalid(
            "adopted_on",
            "adopted_after_next",
        )]));
    }
    Ok(())
}

pub(super) fn check_not_before(previous: Option<Date>, adopted_on: Date) -> Result<(), ApiError> {
    if previous.is_some_and(|previous| adopted_on < previous) {
        return Err(ApiError::Validation(vec![invalid(
            "adopted_on",
            "adopted_before_previous",
        )]));
    }
    Ok(())
}

/// A version as stored.
#[derive(Clone, Copy)]
pub(super) struct VersionRow {
    pub(super) year: i16,
    pub(super) id: Uuid,
    pub(super) number: i16,
    pub(super) adopted_on: Date,
    pub(super) amounts: Amounts,
    pub(super) updated_at: OffsetDateTime,
}

/// The versions matching `year` and `id` (each only when given), by year and
/// number.
pub(super) async fn versions_where(
    conn: &mut PgConnection,
    year: Option<i16>,
    id: Option<Uuid>,
) -> Result<Vec<VersionRow>, ApiError> {
    let rows = sqlx::query!(
        "SELECT id, fiscal_year, number, adopted_on, updated_at,
                income_pad, income_dana_desa, income_tax_share, income_add,
                income_province_aid, income_regency_aid, income_other,
                spending_governance, spending_development, spending_community,
                spending_empowerment, spending_emergency,
                financing_receipts, financing_expenditures
         FROM apbdes_versions
         WHERE ($1::smallint IS NULL OR fiscal_year = $1) AND ($2::uuid IS NULL OR id = $2)
         ORDER BY fiscal_year, number",
        year,
        id,
    )
    .fetch_all(conn)
    .await
    .context("reading the apbdes versions")?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let amounts = amounts_of!(r);
            VersionRow {
                year: r.fiscal_year,
                id: r.id,
                number: r.number,
                adopted_on: r.adopted_on,
                amounts,
                updated_at: r.updated_at,
            }
        })
        .collect())
}

pub(super) fn version_of(row: VersionRow) -> ApbdesVersion {
    ApbdesVersion {
        id: ApbdesVersionId(row.id),
        number: row.number,
        adopted_on: iso(row.adopted_on),
        amounts: row.amounts,
        totals: totals(&row.amounts),
        updated_at: row.updated_at,
    }
}

/// The realisations of a year, by semester.
pub(super) async fn realisations_of(
    conn: &mut PgConnection,
    year: i16,
) -> Result<Vec<ApbdesRealisation>, ApiError> {
    let rows = sqlx::query!(
        "SELECT semester, updated_at,
                income_pad, income_dana_desa, income_tax_share, income_add,
                income_province_aid, income_regency_aid, income_other,
                spending_governance, spending_development, spending_community,
                spending_empowerment, spending_emergency,
                financing_receipts, financing_expenditures
         FROM apbdes_realisations WHERE fiscal_year = $1 ORDER BY semester",
        year,
    )
    .fetch_all(conn)
    .await
    .context("reading the apbdes realisations")?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let amounts = amounts_of!(r);
            ApbdesRealisation {
                semester: r.semester,
                amounts,
                totals: totals(&amounts),
                updated_at: r.updated_at,
            }
        })
        .collect())
}

/// The warnings of a year: realisations over the latest version's budget, and
/// Semester II below Semester I.
pub(super) fn warnings_of(
    versions: &[ApbdesVersion],
    realisations: &[ApbdesRealisation],
) -> Vec<ApbdesWarning> {
    let Some(latest) = versions.last() else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for real in realisations {
        for line in overruns(&latest.amounts, &real.amounts) {
            warnings.push(ApbdesWarning {
                semester: real.semester,
                line: line.to_owned(),
                kind: WarningKind::Overrun,
            });
        }
    }
    if let [first, second] = realisations {
        for line in decreases(&first.amounts, &second.amounts) {
            warnings.push(ApbdesWarning {
                semester: second.semester,
                line: line.to_owned(),
                kind: WarningKind::Decreased,
            });
        }
    }
    warnings
}

/// The year as stored, or `None` without a version.
pub(super) async fn year_in(
    conn: &mut PgConnection,
    year: i16,
) -> Result<Option<ApbdesYear>, ApiError> {
    let versions: Vec<ApbdesVersion> = versions_where(conn, Some(year), None)
        .await?
        .into_iter()
        .map(version_of)
        .collect();
    if versions.is_empty() {
        return Ok(None);
    }
    let realisations = realisations_of(conn, year).await?;
    let warnings = warnings_of(&versions, &realisations);
    Ok(Some(ApbdesYear {
        fiscal_year: year,
        versions,
        realisations,
        warnings,
    }))
}

/// Every year with a version, newest first.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(db: &PgPool) -> Result<Vec<ApbdesYearSummary>, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let versions = versions_where(&mut conn, None, None).await?;
    let semesters = sqlx::query!(
        "SELECT fiscal_year, semester FROM apbdes_realisations ORDER BY fiscal_year, semester"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the realised semesters")?;
    let mut years: Vec<ApbdesYearSummary> = Vec::new();
    for row in versions {
        let year = row.year;
        if years.last().is_none_or(|last| last.fiscal_year != year) {
            years.push(ApbdesYearSummary {
                fiscal_year: year,
                versions: Vec::new(),
                semesters: semesters
                    .iter()
                    .filter(|row| row.fiscal_year == year)
                    .map(|row| row.semester)
                    .collect(),
            });
        }
        if let Some(last) = years.last_mut() {
            last.versions.push(VersionRef {
                id: ApbdesVersionId(row.id),
                number: row.number,
                adopted_on: iso(row.adopted_on),
            });
        }
    }
    years.reverse();
    Ok(years)
}

/// One year with its versions, realisations and warnings.
///
/// # Errors
/// 404 `apbdes_year_not_found` without a version.
pub async fn get(db: &PgPool, year: i16) -> Result<ApbdesYear, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    year_in(&mut conn, year).await?.ok_or_else(year_not_found)
}

/// Serialise the writes of one fiscal year (after the Village lock).
pub(super) async fn lock_year(conn: &mut PgConnection, year: i16) -> Result<(), ApiError> {
    sqlx::query_scalar!(
        r#"SELECT pg_advisory_xact_lock($1) IS NOT NULL AS "locked!""#,
        // Keyed apart from the other advisory lock: "APBD" in the high half.
        0x4150_4244_0000_0000_i64 | i64::from(year)
    )
    .fetch_one(conn)
    .await
    .context("locking the fiscal year")?;
    Ok(())
}

/// Bind the fourteen amounts of a version row.
pub(super) async fn insert_version(
    conn: &mut PgConnection,
    year: i16,
    number: i16,
    adopted_on: Date,
    a: &Amounts,
) -> Result<Uuid, ApiError> {
    let v = a.values();
    Ok(sqlx::query_scalar!(
        "INSERT INTO apbdes_versions (
             fiscal_year, number, adopted_on,
             income_pad, income_dana_desa, income_tax_share, income_add,
             income_province_aid, income_regency_aid, income_other,
             spending_governance, spending_development, spending_community,
             spending_empowerment, spending_emergency,
             financing_receipts, financing_expenditures)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
         RETURNING id",
        year,
        number,
        adopted_on,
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
    .fetch_one(conn)
    .await
    .context("saving the apbdes version")?)
}

/// Create the realisation of a semester from its amounts in storage order.
pub(super) async fn insert_realisation(
    conn: &mut PgConnection,
    year: i16,
    semester: i16,
    v: &[i64; LINES],
) -> Result<(), ApiError> {
    sqlx::query!(
        "INSERT INTO apbdes_realisations (
             fiscal_year, semester,
             income_pad, income_dana_desa, income_tax_share, income_add,
             income_province_aid, income_regency_aid, income_other,
             spending_governance, spending_development, spending_community,
             spending_empowerment, spending_emergency,
             financing_receipts, financing_expenditures, updated_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
                 clock_timestamp())",
        year,
        semester,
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
    .execute(conn)
    .await
    .context("saving the apbdes realisation")?;
    Ok(())
}

/// Replace the amounts of a semester's realisation.
pub(super) async fn update_realisation(
    conn: &mut PgConnection,
    year: i16,
    semester: i16,
    v: &[i64; LINES],
) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE apbdes_realisations SET
             income_pad = $3, income_dana_desa = $4, income_tax_share = $5,
             income_add = $6, income_province_aid = $7, income_regency_aid = $8,
             income_other = $9, spending_governance = $10, spending_development = $11,
             spending_community = $12, spending_empowerment = $13,
             spending_emergency = $14, financing_receipts = $15,
             financing_expenditures = $16, updated_at = clock_timestamp()
         WHERE fiscal_year = $1 AND semester = $2",
        year,
        semester,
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
    .execute(conn)
    .await
    .context("updating the apbdes realisation")?;
    Ok(())
}
