//! Progress per RT, the tick and the Check List. The rules live in
//! [`crate::population::progress`] and [`crate::population::prints`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
    response::Response,
};
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::today;
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::json::ApiJson,
    ids::RegionUnitId,
    population::{
        access::Population,
        prints::{self, PaperInput},
        progress::{self, FamilyRow, Progress},
    },
    print::pdf_response,
};

/// Whether an RT was checked on paper.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RtCheckInput {
    pub checked: bool,
}

/// A malformed id names no RT.
fn rt_id(path: Result<Path<Uuid>, PathRejection>) -> Result<RegionUnitId, ApiError> {
    path.map(|Path(id)| RegionUnitId(id))
        .map_err(|_| ApiError::NotFound("region_unit_not_found"))
}

/// How far each active RT is with its data.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/population/progress",
    operation_id = "getPopulationProgress",
    tag = "population",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every active RT, by Hamlet, RW and RT", body = Progress),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_population_progress(
    State(state): State<AppState>,
    population: Population,
) -> Result<Json<Progress>, ApiError> {
    population.require(Permission::ResidentRead)?;
    Ok(Json(progress::progress(&state.db).await?))
}

/// The Families of one RT, by address and then head's name.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `region_unit_not_found`.
#[utoipa::path(
    get,
    path = "/admin/population/rts/{id}/families",
    operation_id = "listRtFamilies",
    tag = "population",
    params(("id" = Uuid, Path, description = "RT id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Families", body = Vec<FamilyRow>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such RT (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_rt_families(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Vec<FamilyRow>>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let id = rt_id(id)?;
    progress::families_of(&state.db, id).await.map(Json)
}

/// Tick an RT as checked on paper, or take the tick back. Ticking again
/// forgets what changed before.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `region_unit_not_found`; 409
/// `rt_without_families` or `population_locked`.
#[utoipa::path(
    put,
    path = "/admin/population/rts/{id}/check",
    operation_id = "setRtCheck",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "RT id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = RtCheckInput,
    responses(
        (status = 204, description = "The tick is set or gone"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such RT (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "No Family lives in the RT (code rt_without_families), or the Baseline is locked (code population_locked)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn set_rt_check(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<RtCheckInput>, ApiError>,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = rt_id(id)?;
    let (mode, actor) = (population.mode, population.user().id);
    progress::set_check(&state.db, mode, actor, id, input.checked).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The Check List of one RT, to be marked by its head. It holds no NIK or
/// family card number. It leaves an Audit Entry.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `region_unit_not_found`; 503 `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/rts/{id}/check-list",
    operation_id = "printCheckList",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "RT id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PaperInput,
    responses(
        (status = 200, description = "The PDF", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such RT (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print is being made (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_check_list(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<PaperInput>, ApiError>,
) -> Result<Response, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(input) = body?;
    let id = rt_id(id)?;
    let today = today(&state).await?;
    let pdf = prints::check_list(
        &state.db,
        &state.printer,
        population.mode,
        population.user().id,
        today,
        id,
        input.paper,
    )
    .await?;
    Ok(pdf_response(pdf.bytes, &pdf.file_name))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_population_progress))
        .routes(routes!(list_rt_families))
        .routes(routes!(set_rt_check))
        .routes(routes!(print_check_list))
}
