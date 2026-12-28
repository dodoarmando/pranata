//! Temporary Stay routes. The rules live in [`crate::population::stays`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
    response::Response,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::{now, today};
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::json::ApiJson,
    ids::StayId,
    population::{
        access::Population,
        books::stays::{StayRegisterInput, print_register},
        stays::{
            self, EndStayInput, RecordedStay, StayDetail, StayInput, StayNumber, StayPage,
            StaySearch, VoidStayInput,
        },
    },
    print::pdf_response,
};

/// A malformed id names no stay.
fn stay_id(path: Result<Path<Uuid>, PathRejection>) -> Result<StayId, ApiError> {
    path.map(|Path(id)| StayId(id))
        .map_err(|_| ApiError::NotFound("stay_not_found"))
}

/// Record someone who is in the Village for a while and is no Resident of it.
/// It counts in no figure, and works before the lock and after it.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 409 `stale_write`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/stays",
    operation_id = "createStay",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = StayInput,
    responses(
        (status = 200, description = "The same save arrived before; the stay as it is now", body = StayDetail),
        (status = 201, description = "The new stay", body = StayDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The id was saved with other content (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes required, invalid, text_too_long, number_in_text, identity_format, birth_date_or_age, birth_date_future, date_in_future, left_before_arrival)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_stay(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<StayInput>, ApiError>,
) -> Result<(StatusCode, Json<StayDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let now = now(&state).await?;
    let (mode, actor) = (population.mode, population.user().id);
    Ok(
        match stays::create(&state.db, mode, actor, now, input).await? {
            RecordedStay::New(stay) => (StatusCode::CREATED, Json(stay)),
            RecordedStay::Repeated(stay) => (StatusCode::OK, Json(stay)),
        },
    )
}

/// Find Temporary Stays by the name of the guest, the year they arrived in and
/// whether they are still here, identity numbers masked. The search is in the
/// body, so that no address holds a name.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/stays/search",
    operation_id = "listStays",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = StaySearch,
    responses(
        (status = 200, description = "One page of those found, and how many there are", body = StayPage),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes invalid, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_stays(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<StaySearch>, ApiError>,
) -> Result<Json<StayPage>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(input) = body?;
    let today = today(&state).await?;
    stays::search(&state.db, today, &input).await.map(Json)
}

/// A Temporary Stay, its identity number masked.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `stay_not_found`.
#[utoipa::path(
    get,
    path = "/admin/population/stays/{id}",
    operation_id = "getStay",
    tag = "population",
    params(("id" = Uuid, Path, description = "Stay id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The stay", body = StayDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such stay (code stay_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_stay(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<StayDetail>, ApiError> {
    population.require(Permission::ResidentRead)?;
    stays::get(&state.db, stay_id(id)?).await.map(Json)
}

/// Correct a Temporary Stay with everything its form holds. The date someone left
/// can be corrected too, or taken away when they are still here.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `stay_not_found`; 409 `already_voided` or
/// `stale_write`; 422 `validation_failed`.
#[utoipa::path(
    put,
    path = "/admin/population/stays/{id}",
    operation_id = "updateStay",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Stay id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = StayInput,
    responses(
        (status = 200, description = "The stay as it is now", body = StayDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such stay (code stay_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The stay is voided (code already_voided), or someone changed it since (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes required, invalid, text_too_long, number_in_text, identity_format, birth_date_or_age, birth_date_future, date_in_future, left_before_arrival)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_stay(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<StayInput>, ApiError>,
) -> Result<Json<StayDetail>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = stay_id(id)?;
    let today = today(&state).await?;
    let (mode, actor) = (population.mode, population.user().id);
    stays::update(&state.db, mode, actor, today, id, input)
        .await
        .map(Json)
}

/// The full identity number of a Temporary Stay. It leaves an Audit Entry.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `stay_not_found`.
#[utoipa::path(
    post,
    path = "/admin/population/stays/{id}/reveal",
    operation_id = "revealStay",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Stay id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The full number", body = StayNumber),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.sensitive (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such stay (code stay_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reveal_stay(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<StayNumber>, ApiError> {
    population.require(Permission::ResidentSensitive)?;
    let id = stay_id(id)?;
    stays::reveal(&state.db, population.user().id, id)
        .await
        .map(Json)
}

/// Record the day on which someone left the Village again.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `stay_not_found`; 409 `already_voided` or `stay_ended`;
/// 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/stays/{id}/end",
    operation_id = "endStay",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Stay id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = EndStayInput,
    responses(
        (status = 200, description = "The ended stay", body = StayDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such stay (code stay_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The stay is voided (code already_voided), or they left already (code stay_ended)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field left_on, codes date_in_future, left_before_arrival)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn end_stay(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<EndStayInput>, ApiError>,
) -> Result<Json<StayDetail>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = stay_id(id)?;
    let today = today(&state).await?;
    let (mode, actor) = (population.mode, population.user().id);
    stays::end(&state.db, mode, actor, today, id, &input)
        .await
        .map(Json)
}

/// Void a Temporary Stay that should never have been recorded. It is kept with the
/// reason, and is in no register.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `stay_not_found`; 409 `already_voided`; 422
/// `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/stays/{id}/void",
    operation_id = "voidStay",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Stay id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = VoidStayInput,
    responses(
        (status = 200, description = "The voided stay", body = StayDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such stay (code stay_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The stay is voided already (code already_voided)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field reason, codes required, text_too_long, number_in_text)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn void_stay(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<VoidStayInput>, ApiError>,
) -> Result<Json<StayDetail>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = stay_id(id)?;
    let (mode, actor) = (population.mode, population.user().id);
    stays::void(&state.db, mode, actor, state.clock.now(), id, input)
        .await
        .map(Json)
}

/// The Temporary Stay Register of a year as a PDF, book B.4: everyone who arrived in
/// it, with every identity number in full. It is laid out anew each time. Needs
/// Sudo Mode, and the print is recorded.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 422 `validation_failed` or
/// `signer_inactive`; 503 `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/stays/print",
    operation_id = "printStayRegister",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = StayRegisterInput,
    responses(
        (status = 200, description = "The PDF", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.sensitive (code permission_denied), or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field year, code invalid), or who should sign has no active Tenure (code signer_inactive)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print is being made (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_stay_register(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<StayRegisterInput>, ApiError>,
) -> Result<Response, ApiError> {
    population.require(Permission::ResidentSensitive)?;
    population.session.require_sudo(state.clock.now())?;
    let ApiJson(input) = body?;
    let pdf = print_register(
        &state.db,
        &state.printer,
        population.mode,
        population.user().id,
        today(&state).await?,
        &input,
    )
    .await?;
    Ok(pdf_response(pdf.bytes, &pdf.file_name))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_stay))
        .routes(routes!(list_stays))
        .routes(routes!(get_stay))
        .routes(routes!(update_stay))
        .routes(routes!(reveal_stay))
        .routes(routes!(end_stay))
        .routes(routes!(void_stay))
        .routes(routes!(print_stay_register))
}
