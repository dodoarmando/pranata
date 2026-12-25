//! Indeks Desa Editions: the ministry's score, status and dimension scores for
//! the Village, one per data-collection year (D-29, D-35). Scores are integers
//! in score units, 0 to 10 000 on both scales: IDM (0 to 1) in ten-thousandths,
//! Indeks Desa (0 to 100) in hundredths. The scale follows from the year. Every
//! write holds its change, Audit Entry and cache purge job in one transaction
//! and returns the job's id; writes lock the Village row first.

use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::writes::{self, Outcome, enqueue_purge, invalid, lock_village};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{EditionId, UserId},
};

const OBJECT_TYPE: &str = "indeks_desa_edition";
const YEARS: std::ops::RangeInclusive<i32> = 2015..=2100;
const SCORES: std::ops::RangeInclusive<i32> = 0..=10_000;
/// The first year on the Indeks Desa scale.
const FIRST_INDEKS_DESA_YEAR: i16 = 2024;

/// The scale an Edition is scored on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    /// Indeks Desa Membangun (IDM), 0 to 1, before 2024.
    Idm,
    /// Indeks Desa, 0 to 100, from 2024.
    IndeksDesa,
}

const IDM_DIMENSIONS: &[Dimension] = &[
    Dimension::SocialResilience,
    Dimension::EconomicResilience,
    Dimension::EnvironmentalResilience,
];

const INDEKS_DESA_DIMENSIONS: &[Dimension] = &[
    Dimension::BasicServices,
    Dimension::Social,
    Dimension::Economy,
    Dimension::Environment,
    Dimension::Accessibility,
    Dimension::Governance,
];

impl Scale {
    /// The scale of the Edition for a data-collection year.
    #[must_use]
    pub const fn for_year(year: i16) -> Self {
        if year < FIRST_INDEKS_DESA_YEAR {
            Self::Idm
        } else {
            Self::IndeksDesa
        }
    }

    /// The dimensions of the scale, in the order they are shown.
    #[must_use]
    pub const fn dimensions(self) -> &'static [Dimension] {
        match self {
            Self::Idm => IDM_DIMENSIONS,
            Self::IndeksDesa => INDEKS_DESA_DIMENSIONS,
        }
    }

    const fn as_str(self) -> &'static str {
        match self {
            Self::Idm => "idm",
            Self::IndeksDesa => "indeks_desa",
        }
    }

    fn from_db(value: &str) -> anyhow::Result<Self> {
        [Self::Idm, Self::IndeksDesa]
            .into_iter()
            .find(|scale| scale.as_str() == value)
            .with_context(|| format!("unknown stored scale {value}"))
    }
}

/// A dimension the ministry scores separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    SocialResilience,
    EconomicResilience,
    EnvironmentalResilience,
    BasicServices,
    Social,
    Economy,
    Environment,
    Accessibility,
    Governance,
}

impl Dimension {
    const ALL: [Self; 9] = [
        Self::SocialResilience,
        Self::EconomicResilience,
        Self::EnvironmentalResilience,
        Self::BasicServices,
        Self::Social,
        Self::Economy,
        Self::Environment,
        Self::Accessibility,
        Self::Governance,
    ];

    const fn as_str(self) -> &'static str {
        match self {
            Self::SocialResilience => "social_resilience",
            Self::EconomicResilience => "economic_resilience",
            Self::EnvironmentalResilience => "environmental_resilience",
            Self::BasicServices => "basic_services",
            Self::Social => "social",
            Self::Economy => "economy",
            Self::Environment => "environment",
            Self::Accessibility => "accessibility",
            Self::Governance => "governance",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|dimension| dimension.as_str() == value)
    }

    fn from_db(value: &str) -> anyhow::Result<Self> {
        Self::parse(value).with_context(|| format!("unknown stored dimension {value}"))
    }
}

/// The ministry's status for the Village. Entered from its publication, never
/// computed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EditionStatus {
    /// Sangat Tertinggal.
    VeryUnderdeveloped,
    /// Tertinggal.
    Underdeveloped,
    /// Berkembang.
    Developing,
    /// Maju.
    Advanced,
    /// Mandiri.
    Independent,
}

impl EditionStatus {
    const ALL: [Self; 5] = [
        Self::VeryUnderdeveloped,
        Self::Underdeveloped,
        Self::Developing,
        Self::Advanced,
        Self::Independent,
    ];

    const fn as_str(self) -> &'static str {
        match self {
            Self::VeryUnderdeveloped => "very_underdeveloped",
            Self::Underdeveloped => "underdeveloped",
            Self::Developing => "developing",
            Self::Advanced => "advanced",
            Self::Independent => "independent",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }

    fn from_db(value: &str) -> anyhow::Result<Self> {
        Self::parse(value).with_context(|| format!("unknown stored status {value}"))
    }
}

/// The score of one dimension, in score units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DimensionScore {
    pub dimension: Dimension,
    /// 0 to 10 000.
    pub score_units: i32,
}

/// A dimension score as an Administrator submits it. The dimension is text so
/// that an unknown name is a field error, not a malformed body.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DimensionScoreInput {
    /// One of the scale's dimensions: `social_resilience`,
    /// `economic_resilience` or `environmental_resilience` (IDM); `basic_services`,
    /// `social`, `economy`, `environment`, `accessibility` or `governance`
    /// (Indeks Desa).
    pub dimension: String,
    /// 0 to 10 000.
    pub score_units: i32,
}

/// An Edition as the admin screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Edition {
    pub id: EditionId,
    /// The data-collection year.
    pub year: i32,
    pub scale: Scale,
    /// 0 to 10 000: ten-thousandths on the IDM scale, hundredths on the
    /// Indeks Desa scale.
    pub score_units: i32,
    pub status: EditionStatus,
    /// Those entered, in the scale's order.
    pub dimensions: Vec<DimensionScore>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// A new Edition.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewEdition {
    /// 2015 to 2100, unique. Before 2024 the scale is IDM, from 2024 Indeks Desa.
    pub year: i32,
    /// 0 to 10 000.
    pub score_units: i32,
    /// `very_underdeveloped`, `underdeveloped`, `developing`, `advanced` or
    /// `independent`.
    pub status: String,
    /// Optional, one by one; each must belong to the year's scale and appear once.
    pub dimensions: Vec<DimensionScoreInput>,
}

/// The whole Edition as an Administrator edited it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EditionUpdate {
    pub year: i32,
    pub score_units: i32,
    /// `very_underdeveloped`, `underdeveloped`, `developing`, `advanced` or
    /// `independent`.
    pub status: String,
    /// Replaces the whole set of dimension scores.
    pub dimensions: Vec<DimensionScoreInput>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// An Edition on the public site.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicEdition {
    pub year: i32,
    pub scale: Scale,
    pub score_units: i32,
    pub status: EditionStatus,
    pub dimensions: Vec<DimensionScore>,
    /// The score minus the previous year's, only when that Edition exists and
    /// is on the same scale.
    pub change_units: Option<i32>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    year: i32,
    score_units: i32,
    status: EditionStatus,
    dimensions: Vec<DimensionScore>,
}

/// The validated fields of a write.
struct Fields {
    year: i16,
    scale: Scale,
    score_units: i32,
    status: EditionStatus,
    /// In the scale's order.
    dimensions: Vec<DimensionScore>,
}

fn not_found() -> ApiError {
    ApiError::NotFound("edition_not_found")
}

fn push_once(errors: &mut Vec<FieldError>, field: &str, code: &str) {
    if !errors.iter().any(|e| e.field == field && e.code == code) {
        errors.push(invalid(field, code));
    }
}

fn validated(
    year: i32,
    score_units: i32,
    status: &str,
    dimensions: &[DimensionScoreInput],
) -> Result<Fields, ApiError> {
    let mut errors = Vec::new();
    let year = i16::try_from(year).ok().filter(|_| YEARS.contains(&year));
    if year.is_none() {
        errors.push(invalid("year", "year_invalid"));
    }
    if !SCORES.contains(&score_units) {
        errors.push(invalid("score_units", "score_invalid"));
    }
    let status = EditionStatus::parse(status);
    if status.is_none() {
        errors.push(invalid("status", "invalid"));
    }
    let scale = Scale::for_year(year.unwrap_or(FIRST_INDEKS_DESA_YEAR));
    let mut scores = Vec::new();
    for entry in dimensions {
        let known = Dimension::parse(&entry.dimension);
        // An unknown name, or one off the scale, whether it never existed or
        // was left over when the year moved to the other scale.
        if known.is_none()
            || (year.is_some() && known.is_some_and(|d| !scale.dimensions().contains(&d)))
        {
            push_once(&mut errors, "dimensions", "dimension_invalid");
        }
        if let Some(dimension) = known {
            if scores
                .iter()
                .any(|seen: &DimensionScore| seen.dimension == dimension)
            {
                push_once(&mut errors, "dimensions", "duplicate");
            }
            scores.push(DimensionScore {
                dimension,
                score_units: entry.score_units,
            });
        }
        if !SCORES.contains(&entry.score_units) {
            push_once(&mut errors, "dimensions", "score_invalid");
        }
    }
    let (Some(year), Some(status), true) = (year, status, errors.is_empty()) else {
        return Err(ApiError::Validation(errors));
    };
    Ok(Fields {
        year,
        scale,
        score_units,
        status,
        dimensions: ordered(scale, scores),
    })
}

/// Map a unique violation on the year to the problem it means.
fn taken(error: sqlx::Error) -> ApiError {
    let is_year = error.as_database_error().is_some_and(|error| {
        error.is_unique_violation() && error.constraint() == Some("indeks_desa_editions_year_key")
    });
    if is_year {
        ApiError::Conflict("edition_year_taken")
    } else {
        ApiError::from(error)
    }
}

fn ordered(scale: Scale, mut scores: Vec<DimensionScore>) -> Vec<DimensionScore> {
    scores.sort_by_key(|entry| {
        scale
            .dimensions()
            .iter()
            .position(|d| *d == entry.dimension)
    });
    scores
}

/// The dimension scores of the given Editions, keyed by Edition.
async fn dimensions_of(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<DimensionScore>>, ApiError> {
    let rows = sqlx::query!(
        "SELECT edition_id, dimension, score_units FROM indeks_desa_dimensions
         WHERE edition_id = ANY($1)",
        ids
    )
    .fetch_all(conn)
    .await
    .context("reading the dimension scores")?;
    let mut scores: HashMap<Uuid, Vec<DimensionScore>> = HashMap::new();
    for row in rows {
        scores
            .entry(row.edition_id)
            .or_default()
            .push(DimensionScore {
                dimension: Dimension::from_db(&row.dimension)?,
                score_units: row.score_units,
            });
    }
    Ok(scores)
}

async fn replace_dimensions(
    conn: &mut PgConnection,
    id: Uuid,
    scores: &[DimensionScore],
) -> Result<(), ApiError> {
    sqlx::query!(
        "DELETE FROM indeks_desa_dimensions WHERE edition_id = $1",
        id
    )
    .execute(&mut *conn)
    .await
    .context("clearing the dimension scores")?;
    let names: Vec<String> = scores
        .iter()
        .map(|s| s.dimension.as_str().to_owned())
        .collect();
    let units: Vec<i32> = scores.iter().map(|s| s.score_units).collect();
    sqlx::query!(
        "INSERT INTO indeks_desa_dimensions (edition_id, dimension, score_units)
         SELECT $1, t.dimension, t.score_units
         FROM unnest($2::text[], $3::int[]) AS t(dimension, score_units)",
        id,
        &names,
        &units,
    )
    .execute(conn)
    .await
    .context("saving the dimension scores")?;
    Ok(())
}

async fn detail(conn: &mut PgConnection, id: Uuid) -> Result<Edition, ApiError> {
    let row = sqlx::query!(
        "SELECT id, year, scale, score_units, status, updated_at
         FROM indeks_desa_editions WHERE id = $1",
        id
    )
    .fetch_one(&mut *conn)
    .await
    .context("reading the edition")?;
    let scale = Scale::from_db(&row.scale)?;
    let dimensions = dimensions_of(conn, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok(Edition {
        id: EditionId(row.id),
        year: i32::from(row.year),
        scale,
        score_units: row.score_units,
        status: EditionStatus::from_db(&row.status)?,
        dimensions: ordered(scale, dimensions),
        updated_at: row.updated_at,
    })
}

/// The Edition as stored, locked, or 404.
async fn detail_locked(conn: &mut PgConnection, id: EditionId) -> Result<Edition, ApiError> {
    sqlx::query_scalar!(
        "SELECT id FROM indeks_desa_editions WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("locking the edition")?
    .ok_or_else(not_found)?;
    detail(conn, id.0).await
}

/// Every Edition, newest year first.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(db: &PgPool) -> Result<Vec<Edition>, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let rows = sqlx::query!(
        "SELECT id, year, scale, score_units, status, updated_at
         FROM indeks_desa_editions ORDER BY year DESC"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the editions")?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut dimensions = dimensions_of(&mut conn, &ids).await?;
    rows.into_iter()
        .map(|row| {
            let scale = Scale::from_db(&row.scale)?;
            Ok(Edition {
                id: EditionId(row.id),
                year: i32::from(row.year),
                scale,
                score_units: row.score_units,
                status: EditionStatus::from_db(&row.status)?,
                dimensions: ordered(scale, dimensions.remove(&row.id).unwrap_or_default()),
                updated_at: row.updated_at,
            })
        })
        .collect()
}

/// The Editions of the public site, newest year first, each with its change
/// from the previous year on the same scale.
///
/// # Errors
/// Fails when reading fails.
pub async fn public(db: &PgPool) -> Result<Vec<PublicEdition>, ApiError> {
    let editions = list(db).await?;
    let scores: HashMap<i32, (Scale, i32)> = editions
        .iter()
        .map(|e| (e.year, (e.scale, e.score_units)))
        .collect();
    Ok(editions
        .into_iter()
        .map(|e| {
            let change_units = scores
                .get(&(e.year - 1))
                .filter(|(scale, _)| *scale == e.scale)
                .map(|(_, score)| e.score_units - score);
            PublicEdition {
                year: e.year,
                scale: e.scale,
                score_units: e.score_units,
                status: e.status,
                dimensions: e.dimensions,
                change_units,
            }
        })
        .collect())
}

/// Add an Edition.
///
/// # Errors
/// 422 `validation_failed` (field `year`, code `year_invalid`; field
/// `score_units`, code `score_invalid`; field `dimensions`, codes
/// `dimension_invalid`, `duplicate`, `score_invalid`); 409 `edition_year_taken`;
/// 404 `village_not_initialized`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: NewEdition,
) -> Result<(Edition, i64), ApiError> {
    let fields = validated(
        input.year,
        input.score_units,
        &input.status,
        &input.dimensions,
    )?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let id = sqlx::query_scalar!(
        "INSERT INTO indeks_desa_editions (year, scale, score_units, status)
         VALUES ($1, $2, $3, $4) RETURNING id",
        fields.year,
        fields.scale.as_str(),
        fields.score_units,
        fields.status.as_str(),
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    replace_dimensions(&mut tx, id, &fields.dimensions).await?;
    let created = detail(&mut tx, id).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary: format!("Created indeks desa edition {}", created.year),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the edition")?;
    Ok((created, job))
}

/// Replace an Edition's fields and its whole set of dimension scores.
///
/// # Errors
/// 422 `validation_failed` as for [`create`]; 404 `edition_not_found`; 409
/// `edition_year_taken` or `stale_write` when `updated_at` is not the stored one.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: EditionId,
    input: EditionUpdate,
) -> Result<Outcome<Edition>, ApiError> {
    let fields = validated(
        input.year,
        input.score_units,
        &input.status,
        &input.dimensions,
    )?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let before = detail_locked(&mut tx, id).await?;
    if before.updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    let changes = audit::diff(
        &Tracked {
            year: before.year,
            score_units: before.score_units,
            status: before.status,
            dimensions: before.dimensions.clone(),
        },
        &Tracked {
            year: i32::from(fields.year),
            score_units: fields.score_units,
            status: fields.status,
            dimensions: fields.dimensions.clone(),
        },
    );
    if changes.is_empty() {
        return writes::unchanged(tx, before).await;
    }
    sqlx::query!(
        "UPDATE indeks_desa_editions
         SET year = $2, scale = $3, score_units = $4, status = $5, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        fields.year,
        fields.scale.as_str(),
        fields.score_units,
        fields.status.as_str(),
    )
    .execute(&mut *tx)
    .await
    .map_err(taken)?;
    replace_dimensions(&mut tx, id.0, &fields.dimensions).await?;
    let after = detail(&mut tx, id.0).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated indeks desa edition {}", after.year),
            changes,
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the edition")?;
    Ok(Outcome::Changed {
        value: after,
        purge_job: Some(job),
    })
}

/// Delete an Edition and its dimension scores.
///
/// # Errors
/// 404 `edition_not_found`.
pub async fn delete(db: &PgPool, actor: UserId, id: EditionId) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let year = sqlx::query_scalar!(
        "DELETE FROM indeks_desa_editions WHERE id = $1 RETURNING year",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("deleting the edition")?
    .ok_or_else(not_found)?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Deleted indeks desa edition {year}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}
