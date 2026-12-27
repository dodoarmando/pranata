//! Resident routes. The rules live in [`crate::population::families`]: a
//! Resident is always read and written with their Family.

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    response::Response,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::today;
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::json::ApiJson,
    ids::ResidentId,
    population::{
        access::Population,
        families::{
            self, LookupInput, LookupResult, ResidentDetail, ResidentNumbers, TransferInput,
        },
        prints::{self, PaperInput, ResidentListInput},
        search::{self, ResidentPage, ResidentSearch},
    },
    print::pdf_response,
};

/// A malformed id names no Resident.
fn resident_id(path: Result<Path<Uuid>, PathRejection>) -> Result<ResidentId, ApiError> {
    path.map(|Path(id)| ResidentId(id))
        .map_err(|_| ApiError::NotFound("resident_not_found"))
}

/// Find Residents, numbers masked. The search is in the body, so that
/// no address holds a name. Someone found by a full number leaves an Audit
/// Entry, unless the User may see the number anyway.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/residents/search",
    operation_id = "searchResidents",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = ResidentSearch,
    responses(
        (status = 200, description = "One page of those found, and how many there are", body = ResidentPage),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes invalid, text_too_long, age_range)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn search_residents(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<ResidentSearch>, ApiError>,
) -> Result<Json<ResidentPage>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(input) = body?;
    search::residents(&state.db, population.user(), today(&state).await?, &input)
        .await
        .map(Json)
}

/// A Resident with their Family, numbers masked.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `resident_not_found`.
#[utoipa::path(
    get,
    path = "/admin/population/residents/{id}",
    operation_id = "getResident",
    tag = "population",
    params(("id" = Uuid, Path, description = "Resident id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Resident and their Family", body = ResidentDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Resident (code resident_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_resident(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ResidentDetail>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let id = resident_id(id)?;
    families::resident(&state.db, id).await.map(Json)
}

/// The full NIK and family card number of a Resident. It leaves an Audit
/// Entry.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `resident_not_found`.
#[utoipa::path(
    post,
    path = "/admin/population/residents/{id}/reveal",
    operation_id = "revealResident",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Resident id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The full numbers", body = ResidentNumbers),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.sensitive (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Resident (code resident_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reveal_resident(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ResidentNumbers>, ApiError> {
    population.require(Permission::ResidentSensitive)?;
    let id = resident_id(id)?;
    families::reveal_resident(&state.db, population.user().id, id)
        .await
        .map(Json)
}

/// Move a Resident to another Family, as its last member. A Family left
/// empty is deleted.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `resident_not_found`; 409 `population_locked`,
/// `stale_write` or `head_must_stay`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/residents/{id}/transfer",
    operation_id = "transferResident",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Resident id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = TransferInput,
    responses(
        (status = 200, description = "The Resident in the Family they joined", body = ResidentDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Resident (code resident_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is locked (code population_locked), one of the two Families changed since it was read (code stale_write), or they are the head of others who stay (code head_must_stay)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field family_id, codes family_not_found, invalid, too_many_items; field rt_id, code rt_inactive; field relationship, codes head_twice, head_missing)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn transfer_resident(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<TransferInput>, ApiError>,
) -> Result<Json<ResidentDetail>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = resident_id(id)?;
    let (mode, actor) = (population.mode, population.user().id);
    families::transfer(&state.db, mode, actor, id, input)
        .await
        .map(Json)
}

/// The Families that already have a number, or someone with the same name and
/// birth date. The answer names the Family, never a number.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/residents/lookup",
    operation_id = "lookupResidents",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = LookupInput,
    responses(
        (status = 200, description = "The Families found, by what", body = LookupResult),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The birth date is not a date (code validation_failed; field code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn lookup_residents(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<LookupInput>, ApiError>,
) -> Result<Json<LookupResult>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    families::lookup(&state.db, input).await.map(Json)
}

/// The Residents a filter finds, as a PDF with a title. With `with_numbers`
/// it holds every NIK and family card number, which needs `resident.sensitive`
/// and Sudo Mode. The print is recorded with everyone on it.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 422 `validation_failed`; 503
/// `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/residents/print",
    operation_id = "printResidents",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = ResidentListInput,
    responses(
        (status = 200, description = "The list as a PDF", body = Vec<u8>, content_type = "application/pdf"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.read, or with numbers resident.sensitive (code permission_denied), or numbers are asked for while Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes invalid, text_too_long, number_in_text, age_range, nobody_matches)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print still runs (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_residents(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<ResidentListInput>, ApiError>,
) -> Result<Response, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(input) = body?;
    if input.with_numbers {
        population.require(Permission::ResidentSensitive)?;
        population.session.require_sudo(state.clock.now())?;
    }
    let pdf = prints::resident_list(
        &state.db,
        &state.printer,
        population.mode,
        population.user(),
        today(&state).await?,
        &input,
    )
    .await?;
    Ok(pdf_response(pdf.bytes, &pdf.file_name))
}

/// Everything recorded about one Resident, full numbers included, and what was
/// done with it, as a PDF for that Resident. Needs Sudo Mode, and is recorded.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 404 `resident_not_found`; 503
/// `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/residents/{id}/print",
    operation_id = "printResidentRecord",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Resident id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PaperInput,
    responses(
        (status = 200, description = "The Resident's data and history as a PDF", body = Vec<u8>, content_type = "application/pdf"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.sensitive (code permission_denied), or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Resident (code resident_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print still runs (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_resident_record(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<PaperInput>, ApiError>,
) -> Result<Response, ApiError> {
    population.require(Permission::ResidentSensitive)?;
    population.session.require_sudo(state.clock.now())?;
    let ApiJson(input) = body?;
    let pdf = prints::resident_record(
        &state.db,
        &state.printer,
        population.mode,
        population.user().id,
        today(&state).await?,
        resident_id(id)?,
        input.paper,
    )
    .await?;
    Ok(pdf_response(pdf.bytes, &pdf.file_name))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(search_residents))
        .routes(routes!(get_resident))
        .routes(routes!(reveal_resident))
        .routes(routes!(transfer_resident))
        .routes(routes!(lookup_residents))
        .routes(routes!(print_residents))
        .routes(routes!(print_resident_record))
}
