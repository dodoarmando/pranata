//! Village map routes: the office location, facts, borders and boundary. Every
//! admin route needs `village.manage`. The rules live in [`crate::village::map`].

use axum::{
    Json,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
};
use serde_json::Value;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{json::ApiJson, purge::purge_now},
    village::map::{self, MapUpdate, PublicVillageMap, VillageMap},
};

/// The boundary upload may be this large.
const BOUNDARY_BODY_LIMIT: usize = 5 * 1024 * 1024;

/// The village map for the admin screen: office, facts, boundary, tile source
/// and every Landmark.
///
/// # Errors
/// 403 `permission_denied`; 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/admin/village/map",
    operation_id = "getVillageMap",
    tag = "village-map",
    security(("session" = [])),
    responses(
        (status = 200, description = "The village map", body = VillageMap),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_village_map(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<VillageMap>, ApiError> {
    user.require(Permission::VillageManage)?;
    map::get(&state.db).await.map(Json)
}

/// Replace the office location and the village facts, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `office`, code `outside_indonesia`; fact fields, code `invalid`; `borders.*`, code `text_too_long`); 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/village/map",
    operation_id = "putVillageMap",
    tag = "village-map",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = MapUpdate,
    responses(
        (status = 200, description = "The saved map", body = VillageMap),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes outside_indonesia, invalid, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_village_map(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<MapUpdate>, ApiError>,
) -> Result<Json<VillageMap>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (saved, job) = map::update(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok(Json(saved))
}

/// Replace the village boundary with the uploaded `GeoJSON` (a Polygon or
/// `MultiPolygon`, as a geometry, a Feature or a one-Feature collection, in WGS
/// 84), then purge the public cache. The body is limited to 5 MB.
///
/// # Errors
/// 403 `permission_denied`; 422 `boundary_invalid`, `outside_indonesia` or `boundary_too_complex`.
#[utoipa::path(
    put,
    path = "/admin/village/boundary",
    operation_id = "putVillageBoundary",
    tag = "village-map",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body(content = Object, description = "A GeoJSON document, at most 5 MB"),
    responses(
        (status = 200, description = "The map with the new boundary", body = VillageMap),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON, or is over 5 MB (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Not a usable boundary (codes boundary_invalid, outside_indonesia, boundary_too_complex)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_village_boundary(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<Value>, ApiError>,
) -> Result<Json<VillageMap>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(geojson) = body?;
    if let Some(job) = map::set_boundary(&state.db, user.id, Some(&geojson)).await? {
        purge_now(&state, job).await;
    }
    map::get(&state.db).await.map(Json)
}

/// Remove the village boundary, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `village_not_initialized`.
#[utoipa::path(
    delete,
    path = "/admin/village/boundary",
    operation_id = "deleteVillageBoundary",
    tag = "village-map",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    responses(
        (status = 204, description = "The boundary is removed (or there was none)"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_village_boundary(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    if let Some(job) = map::set_boundary(&state.db, user.id, None).await? {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The map for the public site: office, directions link, facts, boundary, tile
/// source, active Landmarks and the region summary.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
#[utoipa::path(
    get,
    path = "/public/village/map",
    operation_id = "getPublicVillageMap",
    tag = "public",
    responses(
        (status = 200, description = "The village map", body = PublicVillageMap),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_village_map(
    State(state): State<AppState>,
) -> Result<Json<PublicVillageMap>, ApiError> {
    map::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_village_map, put_village_map))
        .merge(
            OpenApiRouter::new()
                .routes(routes!(put_village_boundary, delete_village_boundary))
                .layer(DefaultBodyLimit::max(BOUNDARY_BODY_LIMIT)),
        )
        .routes(routes!(get_public_village_map))
}
