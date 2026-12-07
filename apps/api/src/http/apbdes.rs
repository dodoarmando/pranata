//! `APBDes` Summary routes. Every admin route needs `budget.manage`; deleting
//! a version or a realisation also needs Sudo Mode (D-31). The rules live in
//! [`crate::apbdes`].

use axum::{
    Json,
    extract::{
        Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    access::Permission,
    apbdes::{
        self, ApbdesRealisationInput, ApbdesVersion, ApbdesVersionUpdate, ApbdesYear,
        ApbdesYearSummary, NewApbdesVersion, PublicApbdes,
    },
    auth::{CurrentUser, session::AuthSession},
    error::Problem,
    http::{
        json::ApiJson,
        purge::{purge_now, settle},
    },
    ids::ApbdesVersionId,
    writes::{self, invalid},
};

/// A malformed id names no version.
fn version_id(path: Result<Path<Uuid>, PathRejection>) -> Result<ApbdesVersionId, ApiError> {
    path.map(|Path(id)| ApbdesVersionId(id))
        .map_err(|_| ApiError::NotFound("apbdes_version_not_found"))
}

/// A path that cannot be read at all is a bad year.
fn year_of(path: Result<Path<String>, PathRejection>) -> Result<i16, ApiError> {
    let Path(text) =
        path.map_err(|_| ApiError::Validation(vec![invalid("year", "year_invalid")]))?;
    apbdes::parse_year(&text)
}

fn year_and_semester(
    path: Result<Path<(String, String)>, PathRejection>,
) -> Result<(i16, i16), ApiError> {
    let Path((year, semester)) =
        path.map_err(|_| ApiError::Validation(vec![invalid("year", "year_invalid")]))?;
    let year = apbdes::parse_year(&year)?;
    Ok((year, apbdes::parse_semester(&semester)?))
}

/// Every fiscal year with an `APBDes`, newest first.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/apbdes",
    operation_id = "listApbdesYears",
    tag = "apbdes",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every year with a version, newest first", body = Vec<ApbdesYearSummary>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_apbdes_years(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<ApbdesYearSummary>>, ApiError> {
    user.require(Permission::BudgetManage)?;
    apbdes::list(&state.db).await.map(Json)
}

/// One fiscal year: versions, realisations and warnings.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `year`, code `year_invalid`); 404 `apbdes_year_not_found`.
#[utoipa::path(
    get,
    path = "/admin/apbdes/{year}",
    operation_id = "getApbdesYear",
    tag = "apbdes",
    params(("year" = i64, Path, description = "Fiscal year, 2000 to 2100", minimum = 2000, maximum = 2100)),
    security(("session" = [])),
    responses(
        (status = 200, description = "The year", body = ApbdesYear),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The year has no version (code apbdes_year_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad year (code validation_failed; field code year_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_apbdes_year(
    State(state): State<AppState>,
    user: CurrentUser,
    year: Result<Path<String>, PathRejection>,
) -> Result<Json<ApbdesYear>, ApiError> {
    user.require(Permission::BudgetManage)?;
    apbdes::get(&state.db, year_of(year)?).await.map(Json)
}

/// Add the next version of a year (number 1 is the initial `APBDes`, later
/// numbers are amendments), then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `year`, code `year_invalid`; field `adopted_on`, codes `invalid`, `adopted_on_outside_year`, `adopted_before_previous`; fields `amounts.{group}.{line}`, codes `amount_not_whole`, `amount_negative`, `amount_too_large`).
#[utoipa::path(
    post,
    path = "/admin/apbdes/{year}/versions",
    operation_id = "createApbdesVersion",
    tag = "apbdes",
    params(
        ("year" = i64, Path, description = "Fiscal year, 2000 to 2100", minimum = 2000, maximum = 2100),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = NewApbdesVersion,
    responses(
        (status = 201, description = "The new version", body = ApbdesVersion),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_apbdes_version(
    State(state): State<AppState>,
    user: CurrentUser,
    year: Result<Path<String>, PathRejection>,
    body: Result<ApiJson<NewApbdesVersion>, ApiError>,
) -> Result<(StatusCode, Json<ApbdesVersion>), ApiError> {
    user.require(Permission::BudgetManage)?;
    let year = year_of(year)?;
    let ApiJson(input) = body?;
    let (version, job) = apbdes::create_version(&state.db, user.id, year, &input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(version)))
}

/// Correct a version's date and amounts, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (as for creating, and field `adopted_on`, code `adopted_after_next`); 404 `apbdes_version_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/apbdes/versions/{id}",
    operation_id = "putApbdesVersion",
    tag = "apbdes",
    params(
        ("id" = Uuid, Path, description = "Version id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ApbdesVersionUpdate,
    responses(
        (status = 200, description = "The corrected version", body = ApbdesVersion),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such version (code apbdes_version_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_apbdes_version(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ApbdesVersionUpdate>, ApiError>,
) -> Result<Json<ApbdesVersion>, ApiError> {
    user.require(Permission::BudgetManage)?;
    let ApiJson(input) = body?;
    let id = version_id(id)?;
    let outcome = apbdes::update_version(&state.db, user.id, id, &input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete the latest version of a year, in Sudo Mode. The last version of a
/// year takes the year's realisations with it.
///
/// # Errors
/// 403 `permission_denied` or `sudo_required`; 404 `apbdes_version_not_found`; 409 `version_not_latest`.
#[utoipa::path(
    delete,
    path = "/admin/apbdes/versions/{id}",
    operation_id = "deleteApbdesVersion",
    tag = "apbdes",
    params(
        ("id" = Uuid, Path, description = "Version id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The version is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied) or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such version (code apbdes_version_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "A later version exists (code version_not_latest)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_apbdes_version(
    State(state): State<AppState>,
    session: AuthSession,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    session.user.require(Permission::BudgetManage)?;
    session.require_sudo(state.clock.now())?;
    let id = version_id(id)?;
    let job = apbdes::delete_version(&state.db, session.user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Save the cumulative realisation of a semester, then purge the public
/// cache. Answers the whole year, with the warnings the realisation raises.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `year`, code `year_invalid`; field `semester`, code `invalid`; fields `amounts.{group}.{line}`); 409 `apbdes_no_version` or `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/apbdes/{year}/realisations/{semester}",
    operation_id = "putApbdesRealisation",
    tag = "apbdes",
    params(
        ("year" = i64, Path, description = "Fiscal year, 2000 to 2100", minimum = 2000, maximum = 2100),
        ("semester" = i64, Path, description = "1 (up to 30 June) or 2 (up to 31 December)", minimum = 1, maximum = 2),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ApbdesRealisationInput,
    responses(
        (status = 200, description = "The year after the save", body = ApbdesYear),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The year has no version (code apbdes_no_version), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_apbdes_realisation(
    State(state): State<AppState>,
    user: CurrentUser,
    path: Result<Path<(String, String)>, PathRejection>,
    body: Result<ApiJson<ApbdesRealisationInput>, ApiError>,
) -> Result<Json<ApbdesYear>, ApiError> {
    user.require(Permission::BudgetManage)?;
    let (year, semester) = year_and_semester(path)?;
    let ApiJson(input) = body?;
    let outcome = apbdes::put_realisation(&state.db, user.id, year, semester, &input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete the realisation of a semester, in Sudo Mode.
///
/// # Errors
/// 403 `permission_denied` or `sudo_required`; 422 `validation_failed` (field `year`, code `year_invalid`; field `semester`, code `invalid`); 404 `apbdes_realisation_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/apbdes/{year}/realisations/{semester}",
    operation_id = "deleteApbdesRealisation",
    tag = "apbdes",
    params(
        ("year" = i64, Path, description = "Fiscal year, 2000 to 2100", minimum = 2000, maximum = 2100),
        ("semester" = i64, Path, description = "1 or 2", minimum = 1, maximum = 2),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The realisation is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks budget.manage (code permission_denied) or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such realisation (code apbdes_realisation_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad year or semester (code validation_failed)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_apbdes_realisation(
    State(state): State<AppState>,
    session: AuthSession,
    path: Result<Path<(String, String)>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    session.user.require(Permission::BudgetManage)?;
    session.require_sudo(state.clock.now())?;
    let (year, semester) = year_and_semester(path)?;
    let job = apbdes::delete_realisation(&state.db, session.user.id, year, semester).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The year of the public page. Empty text counts as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicApbdesQuery {
    /// The fiscal year, 2000 to 2100; the newest year with a version when absent.
    #[param(value_type = Option<i64>, minimum = 2000, maximum = 2100)]
    year: Option<String>,
}

/// The `APBDes` of a year for the public site: the latest version, spending
/// shares and the latest recorded semester.
///
/// # Errors
/// 404 `village_not_initialized` (checked first) or `apbdes_year_not_found`; 422 `validation_failed` (field `year`, code `year_invalid`).
#[utoipa::path(
    get,
    path = "/public/apbdes",
    operation_id = "getPublicApbdes",
    tag = "public",
    params(PublicApbdesQuery),
    responses(
        (status = 200, description = "The year's APBDes", body = PublicApbdes),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized), or no version exists (code apbdes_year_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Bad year (code validation_failed; field code year_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_apbdes(
    State(state): State<AppState>,
    query: Result<Query<PublicApbdesQuery>, QueryRejection>,
) -> Result<Json<PublicApbdes>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let year = query
        .year
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(apbdes::parse_year)
        .transpose()?;
    apbdes::public(&state.db, year).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_apbdes_years))
        .routes(routes!(put_apbdes_version, delete_apbdes_version))
        .routes(routes!(get_apbdes_year))
        .routes(routes!(create_apbdes_version))
        .routes(routes!(put_apbdes_realisation, delete_apbdes_realisation))
        .routes(routes!(get_public_apbdes))
}
