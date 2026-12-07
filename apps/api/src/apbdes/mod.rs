//! The `APBDes` Summary: the public summary of a fiscal year's village budget
//! (D-27). A year has versions (number 1 the initial `APBDes`, every later
//! number an amendment) and, per semester, a cumulative realisation. Amounts
//! are whole rupiah; totals and percentages are computed. Live when saved, no
//! workflow. Every write holds its change, Audit Entry and purge job in one
//! transaction, behind the Village lock and an advisory lock on the year.

pub mod amounts;
pub mod compute;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use self::{
    amounts::{Amounts, AmountsInput},
    compute::{Totals, basis_points, decreases, overruns, totals},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{ApbdesVersionId, UserId},
    writes::{self, Outcome, enqueue_purge, invalid, lock_village},
};

const VERSION_TYPE: &str = "apbdes_version";
const REALISATION_TYPE: &str = "apbdes_realisation";

/// The fiscal years the tables accept.
pub const YEARS: std::ops::RangeInclusive<i16> = 2000..=2100;

/// Lines that make up the spending shares of the public page.
const SPENDING_LINES: [&str; 5] = [
    "spending.governance",
    "spending.development",
    "spending.community",
    "spending.empowerment",
    "spending.emergency",
];

/// One version of a fiscal year's budget.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApbdesVersion {
    pub id: ApbdesVersionId,
    /// 1 is the initial `APBDes`, later numbers are amendments (Perubahan).
    pub number: i16,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub adopted_on: String,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The cumulative realisation of one semester.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApbdesRealisation {
    /// 1 (up to 30 June) or 2 (up to 31 December).
    pub semester: i16,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a warning says about a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    /// The realisation exceeds the latest version's budget.
    Overrun,
    /// Cumulative Semester II is below Semester I.
    Decreased,
}

/// A line that looks wrong. A warning, never an error (D-27).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ApbdesWarning {
    /// The semester whose realisation is suspect.
    pub semester: i16,
    /// The line key, such as `income.pad`.
    pub line: String,
    pub kind: WarningKind,
}

/// A fiscal year as the admin screen shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApbdesYear {
    pub fiscal_year: i16,
    /// By number.
    pub versions: Vec<ApbdesVersion>,
    /// By semester.
    pub realisations: Vec<ApbdesRealisation>,
    pub warnings: Vec<ApbdesWarning>,
}

/// A version in the list of years.
#[derive(Debug, Serialize, ToSchema)]
pub struct VersionRef {
    pub id: ApbdesVersionId,
    pub number: i16,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub adopted_on: String,
}

/// A fiscal year in the admin list.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApbdesYearSummary {
    pub fiscal_year: i16,
    pub versions: Vec<VersionRef>,
    /// The semesters with a realisation.
    pub semesters: Vec<i16>,
}

/// A new version, or a correction of one.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewApbdesVersion {
    /// `YYYY-MM-DD`: in the fiscal year or the year before, and not before the
    /// previous version's date.
    #[schema(format = Date)]
    pub adopted_on: String,
    pub amounts: AmountsInput,
}

/// The whole version as an Administrator edited it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApbdesVersionUpdate {
    #[schema(format = Date)]
    pub adopted_on: String,
    pub amounts: AmountsInput,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The cumulative amounts of a semester.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApbdesRealisationInput {
    pub amounts: AmountsInput,
    /// `null` (or absent) creates the semester's realisation; otherwise the
    /// value received with it.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub updated_at: Option<OffsetDateTime>,
}

/// A line of the public page with its share, in basis points.
#[derive(Debug, Serialize, ToSchema)]
pub struct LineShare {
    pub line: String,
    /// Hundredths of a percent.
    pub basis_points: i64,
}

/// A line of the realisation with its percentage of the budget line.
#[derive(Debug, Serialize, ToSchema)]
pub struct LineRealisation {
    pub line: String,
    /// Basis points of the budget line; null when the budget line is zero.
    pub value: Option<i64>,
}

/// The version on the public page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicVersion {
    pub number: i16,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub adopted_on: String,
}

/// The latest recorded semester on the public page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicRealisation {
    pub semester: i16,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Each line against the version's budget.
    pub basis_points: Vec<LineRealisation>,
}

/// A fiscal year on the public site.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicApbdes {
    pub fiscal_year: i16,
    /// Every year with a version, newest first.
    pub years: Vec<i16>,
    /// The latest version.
    pub version: PublicVersion,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Each spending line against total spending.
    pub spending_shares: Vec<LineShare>,
    pub realisation: Option<PublicRealisation>,
}

fn year_not_found() -> ApiError {
    ApiError::NotFound("apbdes_year_not_found")
}

fn version_not_found() -> ApiError {
    ApiError::NotFound("apbdes_version_not_found")
}

fn iso(date: Date) -> String {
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
struct Tracked {
    #[serde(skip_serializing_if = "Option::is_none")]
    adopted_on: Option<String>,
    #[serde(flatten)]
    lines: std::collections::BTreeMap<&'static str, i64>,
}

fn tracked(adopted_on: Option<String>, amounts: &Amounts) -> Tracked {
    Tracked {
        adopted_on,
        lines: amounts.lines().into_iter().collect(),
    }
}

/// A date and amounts, checked.
struct Fields {
    adopted_on: Date,
    amounts: Amounts,
}

/// Parse the date and the amounts of a version, reporting every error.
fn checked(adopted_on: &str, amounts: &AmountsInput) -> Result<Fields, ApiError> {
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
fn check_year_of_date(year: i16, adopted_on: Date) -> Result<(), ApiError> {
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

fn check_not_before(previous: Option<Date>, adopted_on: Date) -> Result<(), ApiError> {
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
struct VersionRow {
    year: i16,
    id: Uuid,
    number: i16,
    adopted_on: Date,
    amounts: Amounts,
    updated_at: OffsetDateTime,
}

/// The versions matching `year` and `id` (each only when given), by year and
/// number.
async fn versions_where(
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
            let amounts = Amounts::from_values([
                r.income_pad,
                r.income_dana_desa,
                r.income_tax_share,
                r.income_add,
                r.income_province_aid,
                r.income_regency_aid,
                r.income_other,
                r.spending_governance,
                r.spending_development,
                r.spending_community,
                r.spending_empowerment,
                r.spending_emergency,
                r.financing_receipts,
                r.financing_expenditures,
            ]);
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

fn version_of(row: VersionRow) -> ApbdesVersion {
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
async fn realisations_of(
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
            let amounts = Amounts::from_values([
                r.income_pad,
                r.income_dana_desa,
                r.income_tax_share,
                r.income_add,
                r.income_province_aid,
                r.income_regency_aid,
                r.income_other,
                r.spending_governance,
                r.spending_development,
                r.spending_community,
                r.spending_empowerment,
                r.spending_emergency,
                r.financing_receipts,
                r.financing_expenditures,
            ]);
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
fn warnings_of(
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
async fn year_in(conn: &mut PgConnection, year: i16) -> Result<Option<ApbdesYear>, ApiError> {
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
async fn lock_year(conn: &mut PgConnection, year: i16) -> Result<(), ApiError> {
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
async fn insert_version(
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
/// 422 `validation_failed` as for [`create_version`]; 404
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
                },
            )
            .await?;
        }
    }
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// Create the realisation of a semester from its amounts in storage order.
async fn insert_realisation(
    conn: &mut PgConnection,
    year: i16,
    semester: i16,
    v: &[i64; amounts::LINES],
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
async fn update_realisation(
    conn: &mut PgConnection,
    year: i16,
    semester: i16,
    v: &[i64; amounts::LINES],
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
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// The public page of a year: the newest with a version unless `year` is given.
///
/// # Errors
/// 404 `apbdes_year_not_found`.
pub async fn public(db: &PgPool, year: Option<i16>) -> Result<PublicApbdes, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let mut years: Vec<i16> = sqlx::query_scalar!(
        "SELECT DISTINCT fiscal_year FROM apbdes_versions ORDER BY fiscal_year DESC"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the apbdes years")?;
    let chosen = match year {
        Some(year) => years.contains(&year).then_some(year),
        None => years.first().copied(),
    }
    .ok_or_else(year_not_found)?;
    let shown = year_in(&mut conn, chosen)
        .await?
        .ok_or_else(year_not_found)?;
    let version = shown.versions.last().ok_or_else(year_not_found)?;
    let spending = version.totals.spending;
    let spending_shares = version
        .amounts
        .lines()
        .into_iter()
        .filter(|(key, _)| SPENDING_LINES.contains(key))
        .map(|(key, value)| LineShare {
            line: key.to_owned(),
            basis_points: basis_points(value, spending).unwrap_or(0),
        })
        .collect();
    let realisation = shown.realisations.last().map(|real| PublicRealisation {
        semester: real.semester,
        amounts: real.amounts,
        totals: real.totals,
        basis_points: real
            .amounts
            .lines()
            .into_iter()
            .zip(version.amounts.lines())
            .map(|((key, value), (_, budget))| LineRealisation {
                line: key.to_owned(),
                value: basis_points(value, budget),
            })
            .collect(),
    });
    years.sort_unstable_by(|a, b| b.cmp(a));
    Ok(PublicApbdes {
        fiscal_year: chosen,
        years,
        version: PublicVersion {
            number: version.number,
            adopted_on: version.adopted_on.clone(),
        },
        amounts: version.amounts,
        totals: version.totals,
        spending_shares,
        realisation,
    })
}
