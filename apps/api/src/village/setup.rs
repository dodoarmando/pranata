//! The Setup Wizard: the first Administrator creates the Village from its
//! code (D-02).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{
    ApiError, FieldError,
    ids::UserId,
    jobs::{self, Job},
    region_codes::{self, VillageCode},
    village::{self, InitError, SetupChoices, VillageProfile},
};

/// Longest accepted hamlet term, in characters.
const HAMLET_TERM_MAX: usize = 20;

/// What the wizard previews once a code is typed.
#[derive(Debug, Serialize, ToSchema)]
pub struct VillageCodeLookup {
    /// Dotted 10-digit village code.
    pub code: String,
    pub village: String,
    pub district: String,
    pub regency: String,
    pub province: String,
    /// IANA time zone name.
    pub time_zone: String,
}

/// What the wizard submits.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SetupRequest {
    /// Village code, dotted or plain.
    pub code: String,
    /// What this Village calls its sub-village areas, 1 to 20 characters.
    pub hamlet_term: String,
    /// Whether the areas have an RW level above RT.
    pub region_has_rw: bool,
}

fn field(field: &str, code: &str) -> FieldError {
    FieldError {
        field: field.to_owned(),
        code: code.to_owned(),
    }
}

/// The trimmed hamlet term, or a `hamlet_term_length` field error when it is
/// empty or longer than 20 characters.
pub(crate) fn hamlet_term(input: &str) -> Result<String, FieldError> {
    let term = input.trim();
    if term.is_empty() || term.chars().count() > HAMLET_TERM_MAX {
        return Err(field("hamlet_term", "hamlet_term_length"));
    }
    Ok(term.to_owned())
}

fn parse_code(input: &str) -> Result<VillageCode, FieldError> {
    VillageCode::parse(input).map_err(|_| field("code", "village_code_format"))
}

/// Preview the Village a code names.
///
/// # Errors
/// 422 `validation_failed` (`village_code_format`); 404 `village_code_unknown`.
pub fn lookup(input: &str) -> Result<VillageCodeLookup, ApiError> {
    let code = parse_code(input).map_err(|error| ApiError::Validation(vec![error]))?;
    let record = region_codes::lookup(&code).ok_or(ApiError::NotFound("village_code_unknown"))?;
    Ok(VillageCodeLookup {
        code: code.to_string(),
        village: record.village,
        district: record.district,
        regency: record.regency,
        province: record.province,
        time_zone: record.time_zone.iana_name().to_owned(),
    })
}

/// Create the Village. One transaction holds the row, its Audit Entry and the
/// cache purge job; the job's id is returned with the profile.
///
/// # Errors
/// 422 `validation_failed` (`village_code_format`, `hamlet_term_length`); 404
/// `village_code_unknown`; 409 `setup_completed`.
pub async fn complete(
    db: &PgPool,
    actor: UserId,
    request: &SetupRequest,
) -> Result<(VillageProfile, i64), ApiError> {
    let mut errors = Vec::new();
    let code = parse_code(&request.code)
        .map_err(|error| errors.push(error))
        .ok();
    let hamlet_term = hamlet_term(&request.hamlet_term)
        .map_err(|error| errors.push(error))
        .unwrap_or_default();
    let Some(code) = code.filter(|_| errors.is_empty()) else {
        return Err(ApiError::Validation(errors));
    };
    let choices = SetupChoices {
        hamlet_term,
        region_has_rw: request.region_has_rw,
    };

    let mut tx = db.begin().await.context("starting transaction")?;
    let profile = village::insert(&mut tx, &code, &choices, Some(actor))
        .await
        .map_err(|error| match error {
            InitError::UnknownCode => ApiError::NotFound("village_code_unknown"),
            InitError::AlreadyInitialised => ApiError::Conflict("setup_completed"),
            InitError::Internal(error) => ApiError::Internal(error),
        })?;
    let purge_job =
        jobs::enqueue(&mut tx, Job::PurgePublicCache, OffsetDateTime::now_utc()).await?;
    tx.commit().await.context("committing the setup")?;
    Ok((profile, purge_job))
}
