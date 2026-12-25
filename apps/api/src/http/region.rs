//! Region tree routes. Every route needs `village.manage`; the rules live in
//! [`crate::village::region`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{
        json::ApiJson,
        purge::{purge_now, settle},
    },
    ids::RegionUnitId,
    village::region::{self, HamletNode, RegionChild, RegionTree, RegionUnit, RegionUnitUpdate},
};

/// A malformed id names no Region Unit.
fn unit_id(path: Result<Path<Uuid>, PathRejection>) -> Result<RegionUnitId, ApiError> {
    path.map(|Path(id)| RegionUnitId(id))
        .map_err(|_| ApiError::NotFound("region_unit_not_found"))
}

/// A new Hamlet.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewHamlet {
    /// Without the Hamlet term; trimmed, 1 to 60 characters, unique ignoring
    /// case.
    pub name: String,
}

/// A new RW or RT.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRegionChild {
    /// 1 to 999. An RW's number is unique across the Village, an RT's within
    /// its parent.
    pub number: i32,
}

/// The complete list of Hamlet ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HamletOrder {
    pub ids: Vec<Uuid>,
}

/// The region tree: Hamlets with their RWs and RTs.
///
/// # Errors
/// 403 `permission_denied`; 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/admin/region",
    operation_id = "getRegionTree",
    tag = "region",
    security(("session" = [])),
    responses(
        (status = 200, description = "The region tree", body = RegionTree),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_region_tree(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<RegionTree>, ApiError> {
    user.require(Permission::VillageManage)?;
    region::tree(&state.db).await.map(Json)
}

/// Add a Hamlet after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code
/// `name_length`); 409 `region_name_taken`.
#[utoipa::path(
    post,
    path = "/admin/region/hamlets",
    operation_id = "createHamlet",
    tag = "region",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewHamlet,
    responses(
        (status = 201, description = "The new Hamlet", body = HamletNode),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Another Hamlet has the name, ignoring case (code region_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name (code validation_failed; field code name_length)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_hamlet(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewHamlet>, ApiError>,
) -> Result<(StatusCode, Json<HamletNode>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (hamlet, job) = region::create_hamlet(&state.db, user.id, &input.name).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(hamlet)))
}

/// Add an RW or RT under a unit, then purge the public cache. The parent
/// decides the level: under a Hamlet an RW when the Village has an RW level,
/// otherwise an RT; under an RW an RT.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `number`, code
/// `number_invalid`; field `parent_id`, code `region_parent_invalid`); 404
/// `region_unit_not_found`; 409 `region_parent_inactive` or
/// `region_number_taken`.
#[utoipa::path(
    post,
    path = "/admin/region/units/{id}/children",
    operation_id = "createRegionChild",
    tag = "region",
    params(
        ("id" = Uuid, Path, description = "Parent Region Unit id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = NewRegionChild,
    responses(
        (status = 201, description = "The new RW or RT", body = RegionChild),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Region Unit (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The parent is inactive (code region_parent_inactive) or the number is taken (code region_number_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid number (code validation_failed; field code number_invalid) or a parent that cannot have children (field parent_id, code region_parent_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_region_child(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<NewRegionChild>, ApiError>,
) -> Result<(StatusCode, Json<RegionChild>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = unit_id(id)?;
    let (child, job) = region::create_child(&state.db, user.id, id, input.number).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(child)))
}

/// Rename a Hamlet or renumber an RW or RT, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (fields `name`, `number`;
/// codes `name_length`, `number_invalid`, `invalid`); 404
/// `region_unit_not_found`; 409 `region_name_taken` or `region_number_taken`.
#[utoipa::path(
    patch,
    path = "/admin/region/units/{id}",
    operation_id = "updateRegionUnit",
    tag = "region",
    params(
        ("id" = Uuid, Path, description = "Region Unit id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = RegionUnitUpdate,
    responses(
        (status = 200, description = "The edited unit", body = RegionUnit),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Region Unit (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The name or number is taken (codes region_name_taken, region_number_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes name_length, number_invalid, invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_region_unit(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<RegionUnitUpdate>, ApiError>,
) -> Result<Json<RegionUnit>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = unit_id(id)?;
    let outcome = region::update(&state.db, user.id, id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Deactivate a unit whose RWs and RTs are all inactive, then purge the public
/// cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `region_unit_not_found`; 409
/// `region_unit_has_active_children`, `position_has_active_tenure` or
/// `region_unit_has_families`.
#[utoipa::path(
    post,
    path = "/admin/region/units/{id}/deactivate",
    operation_id = "deactivateRegionUnit",
    tag = "region",
    params(
        ("id" = Uuid, Path, description = "Region Unit id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The deactivated unit", body = RegionUnit),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Region Unit (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "An RW or RT under it is still active (code region_unit_has_active_children), a Hamlet's head Position is held (code position_has_active_tenure), or Families live in the RT (code region_unit_has_families)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn deactivate_region_unit(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<RegionUnit>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = unit_id(id)?;
    let outcome = region::deactivate(&state.db, user.id, id).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Reactivate a unit whose parent is active, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `region_unit_not_found`; 409
/// `region_parent_inactive`.
#[utoipa::path(
    post,
    path = "/admin/region/units/{id}/reactivate",
    operation_id = "reactivateRegionUnit",
    tag = "region",
    params(
        ("id" = Uuid, Path, description = "Region Unit id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The reactivated unit", body = RegionUnit),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Region Unit (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The parent is inactive (code region_parent_inactive)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reactivate_region_unit(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<RegionUnit>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = unit_id(id)?;
    let outcome = region::reactivate(&state.db, user.id, id).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete a unit nothing uses, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `region_unit_not_found`; 409
/// `region_unit_in_use`.
#[utoipa::path(
    delete,
    path = "/admin/region/units/{id}",
    operation_id = "deleteRegionUnit",
    tag = "region",
    params(
        ("id" = Uuid, Path, description = "Region Unit id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The unit is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Region Unit (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The unit has children or is otherwise in use (code region_unit_in_use)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_region_unit(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = unit_id(id)?;
    let job = region::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the Hamlets in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the
/// current Hamlets.
#[utoipa::path(
    put,
    path = "/admin/region/hamlets/order",
    operation_id = "reorderHamlets",
    tag = "region",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = HamletOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current Hamlets (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_hamlets(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<HamletOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let job = region::reorder_hamlets(&state.db, user.id, &input.ids).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_region_tree))
        .routes(routes!(create_hamlet))
        .routes(routes!(reorder_hamlets))
        .routes(routes!(create_region_child))
        .routes(routes!(update_region_unit, delete_region_unit))
        .routes(routes!(deactivate_region_unit))
        .routes(routes!(reactivate_region_unit))
}
