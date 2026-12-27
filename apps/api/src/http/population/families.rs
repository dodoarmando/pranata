//! Family routes. The rules live in [`crate::population::families`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::{now, today};
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::json::ApiJson,
    ids::FamilyId,
    population::{
        access::Population,
        families::{self, Creation, DeleteInput, FamilyDetail, FamilyInput},
        search::{self, FamilyPage, FamilySearch},
    },
};

/// A malformed id names no Family.
fn family_id(path: Result<Path<Uuid>, PathRejection>) -> Result<FamilyId, ApiError> {
    path.map(|Path(id)| FamilyId(id))
        .map_err(|_| ApiError::NotFound("family_not_found"))
}

/// Record a Family with its members. The client chooses the id, so sending
/// the same save again answers with the Family instead of making a second.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 409 `population_locked` or `stale_write`; 422
/// `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/families",
    operation_id = "createFamily",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = FamilyInput,
    responses(
        (status = 200, description = "The same save arrived before; the Family as it was saved", body = FamilyDetail),
        (status = 201, description = "The new Family", body = FamilyDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is locked (code population_locked), or the id was saved with other content (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes required, invalid, text_too_long, too_many_items, card_number_format, card_number_taken, number_in_text, nik_format, nik_twice, nik_is_card_number, nik_taken, resident_elsewhere, birth_date_future, head_missing, head_twice, rt_unknown, rt_inactive)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_family(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<FamilyInput>, ApiError>,
) -> Result<(StatusCode, Json<FamilyDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let today = today(&state).await?;
    let (mode, actor) = (population.mode, population.user().id);
    Ok(
        match families::create(&state.db, mode, actor, today, input).await? {
            Creation::New(family) => (StatusCode::CREATED, Json(family)),
            Creation::Repeated(family) => (StatusCode::OK, Json(family)),
        },
    )
}

/// Find Families, numbers masked. The search is in the body, so that
/// no address holds a name. Someone found by a full number leaves an Audit
/// Entry, unless the User may see the number anyway.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/families/search",
    operation_id = "searchFamilies",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = FamilySearch,
    responses(
        (status = 200, description = "One page of those found, and how many there are", body = FamilyPage),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes invalid, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn search_families(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<FamilySearch>, ApiError>,
) -> Result<Json<FamilyPage>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(input) = body?;
    search::families(&state.db, population.user(), &input)
        .await
        .map(Json)
}

/// A Family with its members, numbers masked.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`.
#[utoipa::path(
    get,
    path = "/admin/population/families/{id}",
    operation_id = "getFamily",
    tag = "population",
    params(("id" = Uuid, Path, description = "Family id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Family", body = FamilyDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_family(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<FamilyDetail>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let id = family_id(id)?;
    families::get(&state.db, id).await.map(Json)
}

/// A Family with its full numbers, as its form needs it. It leaves an Audit
/// Entry.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`.
#[utoipa::path(
    post,
    path = "/admin/population/families/{id}/reveal",
    operation_id = "revealFamily",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Family id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Family with full numbers", body = FamilyInput),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.sensitive (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reveal_family(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<FamilyInput>, ApiError> {
    population.require(Permission::ResidentSensitive)?;
    let id = family_id(id)?;
    families::reveal(&state.db, population.user().id, id)
        .await
        .map(Json)
}

/// Replace a Family with what the form holds; a member left out is deleted.
/// After the lock it only corrects: it holds everyone recorded in the Family and
/// nobody else, and the same RT.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `stale_write`,
/// `members_fixed`, `use_a_move` or `birth_date_of_event`; 422
/// `validation_failed`.
#[utoipa::path(
    put,
    path = "/admin/population/families/{id}",
    operation_id = "updateFamily",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Family id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = FamilyInput,
    responses(
        (status = 200, description = "The Family as saved", body = FamilyDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Family changed since it was read (code stale_write). After the lock also: the members are others than those recorded (code members_fixed), the RT is another (code use_a_move), or the birth date of someone whose Birth is recorded is another (code birth_date_of_event, about that Birth and them)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for createFamily; after the lock a birth date or citizenship that is not known has the code required, and a birth date changed to one after the person first came, changed Family, died or left has the code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_family(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<FamilyInput>, ApiError>,
) -> Result<Json<FamilyDetail>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = family_id(id)?;
    let clock = now(&state).await?;
    let (mode, actor) = (population.mode, population.user().id);
    families::update(&state.db, mode, actor, clock, id, input)
        .await
        .map(Json)
}

/// Delete a Family with its members, as it was last read. It only works before
/// the Baseline is locked.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `population_locked` or
/// `stale_write`.
#[utoipa::path(
    delete,
    path = "/admin/population/families/{id}",
    operation_id = "deleteFamily",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Family id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = DeleteInput,
    responses(
        (status = 204, description = "The Family and its members are deleted"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is locked (code population_locked), or the Family changed since it was read (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_family(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<DeleteInput>, ApiError>,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let id = family_id(id)?;
    let (mode, actor) = (population.mode, population.user().id);
    families::delete(&state.db, mode, actor, id, &input).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_family))
        .routes(routes!(search_families))
        .routes(routes!(get_family, update_family, delete_family))
        .routes(routes!(reveal_family))
}
