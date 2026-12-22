//! Village map routes: the office location, facts, borders and boundary. Every
//! admin route needs `village.manage`. The rules live in [`crate::village::map`].

use axum::{
    Json,
    extract::{
        DefaultBodyLimit, Path, Query, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::StatusCode,
};
use serde::Deserialize;
use serde_json::Value;
use utoipa::IntoParams;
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
    ids::LandmarkId,
    village::{
        landmarks::{self, Landmark, LandmarkOrder, LandmarkUpdate, NewLandmark},
        map::{self, MapUpdate, PublicVillageMap, VillageMap},
    },
};

/// A malformed id names no Landmark.
fn landmark_id(path: Result<Path<Uuid>, PathRejection>) -> Result<LandmarkId, ApiError> {
    path.map(|Path(id)| LandmarkId(id))
        .map_err(|_| ApiError::NotFound("landmark_not_found"))
}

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
    let outcome = map::update(&state.db, user.id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Replace the village boundary with the uploaded `GeoJSON` (a Polygon or
/// `MultiPolygon`, as a geometry, a Feature or a one-Feature collection, in WGS
/// 84), then purge the public cache. The body is limited to 5 MB.
///
/// # Errors
/// 403 `permission_denied`; 413 `file_too_large`; 422 `boundary_invalid`, `outside_indonesia` or `boundary_too_complex`.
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
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 413, description = "Body is over 5 MB (code file_too_large)", body = Problem, content_type = "application/problem+json"),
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

/// What the public map may leave out.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicMapQuery {
    /// `false` answers `boundary: null`; any other value includes it.
    boundary: Option<String>,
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
    params(PublicMapQuery),
    responses(
        (status = 200, description = "The village map", body = PublicVillageMap),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_village_map(
    State(state): State<AppState>,
    query: Result<Query<PublicMapQuery>, QueryRejection>,
) -> Result<Json<PublicVillageMap>, ApiError> {
    // A malformed query is not an error here: it includes the boundary.
    let without = matches!(query, Ok(Query(query)) if query.boundary.as_deref() == Some("false"));
    map::public(&state.db, !without).await.map(Json)
}

/// Add a Landmark after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code `name_length`) or `outside_indonesia`.
#[utoipa::path(
    post,
    path = "/admin/landmarks",
    operation_id = "createLandmark",
    tag = "village-map",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewLandmark,
    responses(
        (status = 201, description = "The new Landmark", body = Landmark),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name (code validation_failed, field code name_length) or coordinates outside Indonesia (code outside_indonesia)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_landmark(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewLandmark>, ApiError>,
) -> Result<(StatusCode, Json<Landmark>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (landmark, job) = landmarks::create(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(landmark)))
}

/// Change a Landmark's name, category or coordinates, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 as for creating; 404 `landmark_not_found`.
#[utoipa::path(
    patch,
    path = "/admin/landmarks/{id}",
    operation_id = "updateLandmark",
    tag = "village-map",
    params(
        ("id" = Uuid, Path, description = "Landmark id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = LandmarkUpdate,
    responses(
        (status = 200, description = "The changed Landmark", body = Landmark),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Landmark (code landmark_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name (code validation_failed, field code name_length) or coordinates outside Indonesia (code outside_indonesia)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_landmark(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<LandmarkUpdate>, ApiError>,
) -> Result<Json<Landmark>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = landmark_id(id)?;
    let outcome = landmarks::update(&state.db, user.id, id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Hide a Landmark from the public map, then purge the public cache. Landmarks are never deleted.
///
/// # Errors
/// 403 `permission_denied`; 404 `landmark_not_found`.
#[utoipa::path(
    post,
    path = "/admin/landmarks/{id}/deactivate",
    operation_id = "deactivateLandmark",
    tag = "village-map",
    params(
        ("id" = Uuid, Path, description = "Landmark id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The deactivated Landmark", body = Landmark),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Landmark (code landmark_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn deactivate_landmark(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Landmark>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = landmark_id(id)?;
    let outcome = landmarks::set_active(&state.db, user.id, id, false).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Show a Landmark on the public map again, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `landmark_not_found`.
#[utoipa::path(
    post,
    path = "/admin/landmarks/{id}/reactivate",
    operation_id = "reactivateLandmark",
    tag = "village-map",
    params(
        ("id" = Uuid, Path, description = "Landmark id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 200, description = "The reactivated Landmark", body = Landmark),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Landmark (code landmark_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reactivate_landmark(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Landmark>, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = landmark_id(id)?;
    let outcome = landmarks::set_active(&state.db, user.id, id, true).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Put the Landmarks in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current Landmarks.
#[utoipa::path(
    put,
    path = "/admin/landmarks/order",
    operation_id = "reorderLandmarks",
    tag = "village-map",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = LandmarkOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current Landmarks (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_landmarks(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<LandmarkOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let job = landmarks::reorder(&state.db, user.id, &input.ids).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_village_map, put_village_map))
        .merge(
            OpenApiRouter::new()
                .routes(routes!(put_village_boundary, delete_village_boundary))
                .layer(DefaultBodyLimit::max(BOUNDARY_BODY_LIMIT)),
        )
        .routes(routes!(create_landmark))
        .routes(routes!(reorder_landmarks))
        .routes(routes!(update_landmark))
        .routes(routes!(deactivate_landmark))
        .routes(routes!(reactivate_landmark))
        .routes(routes!(get_public_village_map))
}
