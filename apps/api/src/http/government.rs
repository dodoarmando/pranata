//! Position, Official and Tenure routes. Every route needs `village.manage`, except
//! that listing Officials also allows `user.manage` (the Users screen links
//! Users to Officials). The rules live in [`crate::government`].

use axum::{
    Json,
    extract::{
        Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::StatusCode,
};
use serde::Deserialize;
use time::Date;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    government::{
        officials::{self, OfficialInput, OfficialSummary},
        positions::{self, NewPosition, PositionDetail, PositionOrder, PositionUpdate},
        tenures::{
            self, NewTenure, PublicGovernment, TenureDetail, TenureEnd, TenureStatus, TenureUpdate,
        },
    },
    http::{json::ApiJson, purge::purge_now},
    ids::{OfficialId, PositionId, TenureId},
    village,
};

/// A malformed id names no Position.
fn position_id(path: Result<Path<Uuid>, PathRejection>) -> Result<PositionId, ApiError> {
    path.map(|Path(id)| PositionId(id))
        .map_err(|_| ApiError::NotFound("position_not_found"))
}

/// A malformed id names no Official.
fn official_id(path: Result<Path<Uuid>, PathRejection>) -> Result<OfficialId, ApiError> {
    path.map(|Path(id)| OfficialId(id))
        .map_err(|_| ApiError::NotFound("official_not_found"))
}

/// A malformed id names no Tenure.
fn tenure_id(path: Result<Path<Uuid>, PathRejection>) -> Result<TenureId, ApiError> {
    path.map(|Path(id)| TenureId(id))
        .map_err(|_| ApiError::NotFound("tenure_not_found"))
}

/// Today's date in the Village's time zone.
async fn today(state: &AppState) -> Result<Date, ApiError> {
    let offset = village::time_zone(&state.db).await?.utc_offset();
    Ok(state.clock.now().to_offset(offset).date())
}

/// Every Position in the order the Village lists them.
///
/// # Errors
/// 403 `permission_denied`; 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/admin/positions",
    operation_id = "listPositions",
    tag = "government",

    security(("session" = [])),
    responses(
        (status = 200, description = "Every Position", body = Vec<PositionDetail>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_positions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<PositionDetail>>, ApiError> {
    user.require(Permission::VillageManage)?;
    positions::list(&state.db).await.map(Json)
}

/// Add a Hamlet head or another post after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `kind`, code `position_kind_invalid`; field `hamlet_id`, codes `hamlet_not_found`, `invalid`; field `name`, codes `name_length`, `position_name_derived`); 409 `position_name_taken` or `hamlet_has_head_position`.
#[utoipa::path(
    post,
    path = "/admin/positions",
    operation_id = "createPosition",
    tag = "government",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewPosition,
    responses(
        (status = 201, description = "The new Position", body = PositionDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The name is taken ignoring case (code position_name_taken) or the Hamlet already has a head Position (code hamlet_has_head_position)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes position_kind_invalid, hamlet_not_found, name_length, position_name_derived, invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_position(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewPosition>, ApiError>,
) -> Result<(StatusCode, Json<PositionDetail>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (position, job) = positions::create(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(position)))
}

/// Rename a Position, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, codes `name_length`, `position_name_derived`); 404 `position_not_found`; 409 `position_name_taken`.
#[utoipa::path(
    patch,
    path = "/admin/positions/{id}",
    operation_id = "updatePosition",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Position id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PositionUpdate,
    responses(
        (status = 200, description = "The edited Position", body = PositionDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Position (code position_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Another Position has the name, ignoring case (code position_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name (code validation_failed; field codes name_length, position_name_derived)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_position(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<PositionUpdate>, ApiError>,
) -> Result<Json<PositionDetail>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = position_id(id)?;
    let (position, job) = positions::update(&state.db, user.id, id, input).await?;
    purge_now(&state, job).await;
    Ok(Json(position))
}

/// Deactivate a Position nobody holds, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `position_not_found`; 409 `position_builtin` or `position_has_active_tenure`.
#[utoipa::path(
    post,
    path = "/admin/positions/{id}/deactivate",
    operation_id = "deactivatePosition",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Position id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The deactivated Position", body = PositionDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Position (code position_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "It is the village head (code position_builtin) or an Official still holds it (code position_has_active_tenure)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn deactivate_position(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PositionDetail>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = position_id(id)?;
    let (position, job) = positions::deactivate(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(Json(position))
}

/// Reactivate a Position, then purge the public cache. A Hamlet head needs its Hamlet active.
///
/// # Errors
/// 403 `permission_denied`; 404 `position_not_found`; 409 `region_parent_inactive`.
#[utoipa::path(
    post,
    path = "/admin/positions/{id}/reactivate",
    operation_id = "reactivatePosition",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Position id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The reactivated Position", body = PositionDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Position (code position_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Hamlet is inactive (code region_parent_inactive)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reactivate_position(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<PositionDetail>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = position_id(id)?;
    let (position, job) = positions::reactivate(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(Json(position))
}

/// Put the Positions in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current Positions.
#[utoipa::path(
    put,
    path = "/admin/positions/order",
    operation_id = "reorderPositions",
    tag = "government",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = PositionOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current Positions (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_positions(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<PositionOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let job = positions::reorder(&state.db, user.id, &input.ids).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Every Official: active first, then by name.
///
/// # Errors
/// 403 `permission_denied` without `village.manage` or `user.manage`.
#[utoipa::path(
    get,
    path = "/admin/officials",
    operation_id = "listOfficials",
    tag = "government",

    security(("session" = [])),
    responses(
        (status = 200, description = "Every Official", body = Vec<OfficialSummary>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks both village.manage and user.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_officials(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<OfficialSummary>>, ApiError> {
    user.require_any(&[Permission::VillageManage, Permission::UserManage])?;
    officials::list(&state.db).await.map(Json)
}

/// Add an Official, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code `name_length`; field `nipd`, code `text_too_long`) or `photo_not_ready`.
#[utoipa::path(
    post,
    path = "/admin/officials",
    operation_id = "createOfficial",
    tag = "government",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = OfficialInput,
    responses(
        (status = 201, description = "The new Official", body = OfficialSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes name_length, text_too_long) or a photo that is not a ready image (code photo_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_official(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<OfficialInput>, ApiError>,
) -> Result<(StatusCode, Json<OfficialSummary>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (official, job) = officials::create(&state.db, user.id, &input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(official)))
}

/// Replace an Official's name, NIPD and photo, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` or `photo_not_ready`; 404 `official_not_found`.
#[utoipa::path(
    patch,
    path = "/admin/officials/{id}",
    operation_id = "updateOfficial",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Official id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = OfficialInput,
    responses(
        (status = 200, description = "The edited Official", body = OfficialSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Official (code official_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes name_length, text_too_long) or a photo that is not a ready image (code photo_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_official(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<OfficialInput>, ApiError>,
) -> Result<Json<OfficialSummary>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = official_id(id)?;
    let (official, job) = officials::update(&state.db, user.id, id, &input).await?;
    purge_now(&state, job).await;
    Ok(Json(official))
}

/// Deactivate an Official who holds no Position, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `official_not_found`; 409 `official_has_active_tenure`.
#[utoipa::path(
    post,
    path = "/admin/officials/{id}/deactivate",
    operation_id = "deactivateOfficial",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Official id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The deactivated Official", body = OfficialSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Official (code official_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Official still holds a Position (code official_has_active_tenure)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn deactivate_official(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<OfficialSummary>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = official_id(id)?;
    let (official, job) = officials::deactivate(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(Json(official))
}

/// Reactivate an Official, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `official_not_found`.
#[utoipa::path(
    post,
    path = "/admin/officials/{id}/reactivate",
    operation_id = "reactivateOfficial",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Official id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The reactivated Official", body = OfficialSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Official (code official_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reactivate_official(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<OfficialSummary>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = official_id(id)?;
    let (official, job) = officials::reactivate(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(Json(official))
}

/// Which Tenures `listTenures` returns.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TenureQuery {
    /// `active` or `ended`; every Tenure when missing.
    #[param(inline)]
    status: Option<TenureStatus>,
}

fn rejected(_: QueryRejection) -> ApiError {
    ApiError::Validation(vec![crate::FieldError {
        field: "status".to_owned(),
        code: "invalid".to_owned(),
    }])
}

/// Tenures: active ones in Position order, ended ones by end date, latest first.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `status`, code `invalid`).
#[utoipa::path(
    get,
    path = "/admin/tenures",
    operation_id = "listTenures",
    tag = "government",
    params(TenureQuery),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Tenures", body = Vec<TenureDetail>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Unknown status (code validation_failed; field status, code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_tenures(
    State(state): State<AppState>,
    user: CurrentUser,
    query: Result<Query<TenureQuery>, QueryRejection>,
) -> Result<Json<Vec<TenureDetail>>, ApiError> {
    user.require(Permission::VillageManage)?;
    let Query(query) = query.map_err(rejected)?;
    tenures::list(&state.db, query.status).await.map(Json)
}

/// Record a Tenure, then purge the public cache. A Position has one active
/// Tenure; past Tenures are recorded with an end date.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (fields `starts_on`, `ends_on`: codes `invalid`, `date_in_future`, `range_invalid`; field `decree_number`: code `text_too_long`); 404 `position_not_found` or `official_not_found`; 409 `position_inactive`, `official_inactive`, `position_has_active_tenure` or `tenure_overlaps`.
#[utoipa::path(
    post,
    path = "/admin/tenures",
    operation_id = "createTenure",
    tag = "government",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewTenure,
    responses(
        (status = 201, description = "The new Tenure", body = TenureDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Position or Official (code position_not_found or official_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Position or Official is inactive (code position_inactive or official_inactive), the Position already has an active Tenure (code position_has_active_tenure) or the dates overlap another Tenure of it (code tenure_overlaps)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes invalid, date_in_future, range_invalid, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_tenure(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewTenure>, ApiError>,
) -> Result<(StatusCode, Json<TenureDetail>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let today = today(&state).await?;
    let (tenure, job) = tenures::create(&state.db, user.id, today, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(tenure)))
}

/// Correct a Tenure, then purge the public cache. `ends_on` changes only on a Tenure that has ended.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (as `createTenure`; field `ends_on`, code `invalid` on a Tenure that has not ended); 404 `tenure_not_found`; 409 `position_has_active_tenure` or `tenure_overlaps`.
#[utoipa::path(
    patch,
    path = "/admin/tenures/{id}",
    operation_id = "updateTenure",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Tenure id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = TenureUpdate,
    responses(
        (status = 200, description = "The corrected Tenure", body = TenureDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Tenure (code tenure_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The dates overlap another Tenure of the Position (code tenure_overlaps)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes invalid, date_in_future, range_invalid, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_tenure(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<TenureUpdate>, ApiError>,
) -> Result<Json<TenureDetail>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = tenure_id(id)?;
    let today = today(&state).await?;
    let (tenure, job) = tenures::update(&state.db, user.id, today, id, input).await?;
    purge_now(&state, job).await;
    Ok(Json(tenure))
}

/// End an active Tenure, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `ends_on`, codes `invalid`, `date_in_future`, `range_invalid`); 404 `tenure_not_found`; 409 `tenure_ended`.
#[utoipa::path(
    post,
    path = "/admin/tenures/{id}/end",
    operation_id = "endTenure",
    tag = "government",
    params(
        ("id" = Uuid, Path, description = "Tenure id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = TenureEnd,
    responses(
        (status = 200, description = "The ended Tenure", body = TenureDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Tenure (code tenure_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Tenure has already ended (code tenure_ended)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid date (code validation_failed; field ends_on, codes invalid, date_in_future, range_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn end_tenure(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<TenureEnd>, ApiError>,
) -> Result<Json<TenureDetail>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = tenure_id(id)?;
    let today = today(&state).await?;
    let (tenure, job) = tenures::end(&state.db, user.id, today, id, input).await?;
    purge_now(&state, job).await;
    Ok(Json(tenure))
}

/// The village government: the head, every other active Position with its
/// holder or a vacancy, and the past village heads.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
#[utoipa::path(
    get,
    path = "/public/government",
    operation_id = "getPublicGovernment",
    tag = "public",
    responses(
        (status = 200, description = "The village government", body = PublicGovernment),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_government(
    State(state): State<AppState>,
) -> Result<Json<PublicGovernment>, ApiError> {
    tenures::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_positions, create_position))
        .routes(routes!(reorder_positions))
        .routes(routes!(update_position))
        .routes(routes!(deactivate_position))
        .routes(routes!(reactivate_position))
        .routes(routes!(list_officials, create_official))
        .routes(routes!(update_official))
        .routes(routes!(deactivate_official))
        .routes(routes!(reactivate_official))
        .routes(routes!(list_tenures, create_tenure))
        .routes(routes!(update_tenure))
        .routes(routes!(end_tenure))
        .routes(routes!(get_public_government))
}
