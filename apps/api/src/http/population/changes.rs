//! Routes of dated changes. The rules live in [`crate::population::changes`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use super::now;
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::json::ApiJson,
    ids::ChangeId,
    population::{
        access::Population,
        changes::{
            self, ArrivalInput, BirthInput, ChangeDetail, ChangePage, ChangeSearch, DeathInput,
            DepartureInput, MoveInput, Recorded, RegroupInput, VoidInput,
        },
    },
};

/// The change, and whether it is new.
fn answer(recorded: Recorded) -> (StatusCode, Json<ChangeDetail>) {
    match recorded {
        Recorded::New(change) => (StatusCode::CREATED, Json(change)),
        Recorded::Repeated(change) => (StatusCode::OK, Json(change)),
    }
}

/// Record that a child was born into a Family. The client chooses the id, so
/// sending the same save again answers with the change instead of making a
/// second.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `population_not_locked` or
/// `stale_write`; 422 `event_date_future`, `event_date_too_early` or
/// `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/births",
    operation_id = "recordBirth",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = BirthInput,
    responses(
        (status = 200, description = "The same save arrived before; the change it made", body = ChangeDetail),
        (status = 201, description = "The new change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), or the Family changed since it was read or the id was saved with other content (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The date is after today (code event_date_future) or before the Family came into being (code event_date_too_early, about that change), or invalid fields (code validation_failed; fields child.…, codes as for createFamily and required; field members, codes head_missing, head_twice, too_many_items; field rt_id, code rt_inactive)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn record_birth(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<BirthInput>, ApiError>,
) -> Result<(StatusCode, Json<ChangeDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    changes::record_birth(&state.db, actor, mode, input, now(&state).await?)
        .await
        .map(answer)
}

/// Record that a Resident died. A repeated save is answered as for
/// `recordBirth`.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `resident_not_found`; 409 `population_not_locked`,
/// `stale_write` or `resident_not_active`; 422 `event_date_future`,
/// `event_date_too_early`, `new_head_needed` or `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/deaths",
    operation_id = "recordDeath",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = DeathInput,
    responses(
        (status = 200, description = "The same save arrived before; the change it made", body = ChangeDetail),
        (status = 201, description = "The new change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Resident (code resident_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), the Family changed since it was read or the id was saved with other content (code stale_write), or they already died or left (code resident_not_active)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The date is after today (code event_date_future) or before the last change of where they live (code event_date_too_early, about that change), they are the head of others who stay (code new_head_needed), or invalid fields (code validation_failed; field header.happened_on, code invalid, for a date before their birth; field place, codes text_too_long, number_in_text; fields new_head.…, codes invalid, required, head_twice)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn record_death(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<DeathInput>, ApiError>,
) -> Result<(StatusCode, Json<ChangeDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    changes::record_death(&state.db, actor, mode, input, now(&state).await?)
        .await
        .map(answer)
}

/// Record that people moved into the Village, as a new Family or into one that
/// is there. A repeated save is answered as for `recordBirth`.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `population_not_locked`,
/// `stale_write`, `nik_left` or `nik_of_dead`; 422 `event_date_future`,
/// `event_date_too_early` or `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/arrivals",
    operation_id = "recordArrival",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = ArrivalInput,
    responses(
        (status = 200, description = "The same save arrived before; the change it made", body = ChangeDetail),
        (status = 201, description = "The new change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family to join (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked); the Family changed since it was read, or an id was saved with other content (code stale_write); a NIK is that of someone who left and is not in returning (code nik_left, about them) or who died (code nik_of_dead, about them and their Death)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The date is after today (code event_date_future) or before what has to come first (code event_date_too_early, about that change), or invalid fields (code validation_failed; field codes as for createFamily; field returning, code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn record_arrival(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<ArrivalInput>, ApiError>,
) -> Result<(StatusCode, Json<ChangeDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    changes::record_arrival(&state.db, actor, mode, input, now(&state).await?)
        .await
        .map(answer)
}

/// Record that a Family, or some of its members, moved out of the Village. A
/// repeated save is answered as for `recordBirth`.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `population_not_locked` or
/// `stale_write`; 422 `event_date_future`, `event_date_too_early`,
/// `new_head_needed` or `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/departures",
    operation_id = "recordDeparture",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = DepartureInput,
    responses(
        (status = 200, description = "The same save arrived before; the change it made", body = ChangeDetail),
        (status = 201, description = "The new change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), or the Family changed since it was read or the id was saved with other content (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The date is after today (code event_date_future) or before the last change of where one of them lives (code event_date_too_early, about that change), the head goes while others stay (code new_head_needed), or invalid fields (code validation_failed; field header.happened_on, code invalid, for a date before the birth of one of them; field residents, codes required, invalid; field to, codes text_too_long, number_in_text; fields new_head.…, codes invalid, required, head_twice)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn record_departure(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<DepartureInput>, ApiError>,
) -> Result<(StatusCode, Json<ChangeDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    changes::record_departure(&state.db, actor, mode, input, now(&state).await?)
        .await
        .map(answer)
}

/// Move Families to another RT, all of them or none. A repeated save is answered
/// as for `recordBirth`.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `population_not_locked` or
/// `stale_write`; 422 `event_date_future`, `event_date_too_early`, `same_rt` or
/// `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/moves",
    operation_id = "moveFamilies",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = MoveInput,
    responses(
        (status = 200, description = "The same save arrived before; the change it made", body = ChangeDetail),
        (status = 201, description = "The new change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), a Family changed since it was read (code stale_write, about those that did) or the id was saved with other content (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The date is after today (code event_date_future) or before one of them came into being, last moved or was last used again (code event_date_too_early, about that change), some are at that RT already (code same_rt, about them), or invalid fields (code validation_failed; field families, codes required, too_many_items, and invalid for one that stands twice or that nobody lives in; field rt_id, codes rt_unknown, rt_inactive; field address, codes text_too_long, number_in_text, and invalid for several Families)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn move_families(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<MoveInput>, ApiError>,
) -> Result<(StatusCode, Json<ChangeDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    changes::record_move(&state.db, actor, mode, input, now(&state).await?)
        .await
        .map(answer)
}

/// Let members of one or more Families form a new one, or join another. A
/// repeated save is answered as for `recordBirth`.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `family_not_found`; 409 `population_not_locked` or
/// `stale_write`; 422 `event_date_future`, `event_date_too_early`,
/// `new_head_needed` or `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/regroups",
    operation_id = "regroupFamilies",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = RegroupInput,
    responses(
        (status = 200, description = "The same save arrived before; the change it made", body = ChangeDetail),
        (status = 201, description = "The new change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Family (code family_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), a Family changed since it was read (code stale_write, about those that did) or an id was saved with other content (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The date is after today (code event_date_future) or before what has to come first (code event_date_too_early, about that change), a head goes while others stay (code new_head_needed, about that Family), or invalid fields (code validation_failed; field header.happened_on, code invalid, for a date before the birth of one of them; field movers, codes required, head_missing, head_twice, too_many_items; fields movers.N.resident, code invalid, and movers.N.nik, code nik_is_card_number; field sources, codes required, too_many_items, and invalid for one that stands twice, that nobody leaves or that they go to; fields new_heads.N…, as new_head for recordDeath; fields card_number, codes card_number_format, card_number_taken; field address, codes text_too_long, number_in_text; field rt_id, codes rt_unknown, rt_inactive)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn regroup_families(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<RegroupInput>, ApiError>,
) -> Result<(StatusCode, Json<ChangeDetail>), ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    changes::record_regroup(&state.db, actor, mode, input, now(&state).await?)
        .await
        .map(answer)
}

/// Find dated changes, the latest date first. The filter is in the body, as in
/// every search for people.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 422 `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/search",
    operation_id = "listChanges",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = ChangeSearch,
    responses(
        (status = 200, description = "One page of those found, and how many there are", body = ChangePage),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; fields month, page, code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_changes(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<ChangeSearch>, ApiError>,
) -> Result<Json<ChangePage>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(input) = body?;
    changes::search(&state.db, &input).await.map(Json)
}

/// One dated change with everyone and every Family it concerns.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `change_not_found`.
#[utoipa::path(
    get,
    path = "/admin/population/changes/{id}",
    operation_id = "getChange",
    tag = "population",
    params(("id" = Uuid, Path, description = "Change id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The change", body = ChangeDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such change (code change_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_change(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ChangeDetail>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let Path(id) = id.map_err(|_| ApiError::NotFound("change_not_found"))?;
    changes::get(&state.db, ChangeId(id)).await.map(Json)
}

/// Void a change that was wrong. It puts back what the change did, the newest
/// first, and the change stays recorded with the reason.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `change_not_found`; 409 `population_not_locked`,
/// `already_voided`, `newer_change` or `relationships_needed`; 422
/// `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/changes/{id}/void",
    operation_id = "voidChange",
    tag = "population",
    params(
        ("id" = Uuid, Path, description = "Change id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = VoidInput,
    responses(
        (status = 200, description = "The voided change", body = ChangeDetail),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such change (code change_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), the change is voided already (code already_voided), a later one has to be voided first (code newer_change, about that change), or people would live in a Family without one head (code relationships_needed, about them and their Families; send what each of them is from now on in relationships)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field reason, codes required, text_too_long, number_in_text; field rt_id, code rt_inactive, for an RT that people would return to; field members, code too_many_items, when a Family that people would return to has too many members by now; field relationships, codes head_missing, head_twice, and invalid when nobody was asked about)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn void_change(
    State(state): State<AppState>,
    population: Population,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<VoidInput>, ApiError>,
) -> Result<Json<ChangeDetail>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let Path(id) = id.map_err(|_| ApiError::NotFound("change_not_found"))?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    let clock = now(&state).await?;
    changes::void_change(&state.db, actor, mode, ChangeId(id), input, clock)
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(record_birth))
        .routes(routes!(record_death))
        .routes(routes!(record_arrival))
        .routes(routes!(record_departure))
        .routes(routes!(move_families))
        .routes(routes!(regroup_families))
        .routes(routes!(list_changes))
        .routes(routes!(get_change))
        .routes(routes!(void_change))
}
