//! Institution routes. Every route needs `village.manage`. The rules live in
//! [`crate::institutions`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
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
    ids::InstitutionId,
    institutions::{self, Institution, InstitutionOrder, InstitutionUpdate, NewInstitution},
};

/// A malformed id names no Institution.
fn institution_id(path: Result<Path<Uuid>, PathRejection>) -> Result<InstitutionId, ApiError> {
    path.map(|Path(id)| InstitutionId(id))
        .map_err(|_| ApiError::NotFound("institution_not_found"))
}

/// Every Institution in the order the Village lists them.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/institutions",
    operation_id = "listInstitutions",
    tag = "institutions",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every Institution", body = Vec<Institution>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_institutions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<Institution>>, ApiError> {
    user.require(Permission::VillageManage)?;
    institutions::list(&state.db).await.map(Json)
}

/// Add an Institution after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code `name_length`; fields `abbreviation`, `description`, code `text_too_long`; field `members`, codes `too_many_items`, `required`, `text_too_long`); 409 `institution_name_taken`.
#[utoipa::path(
    post,
    path = "/admin/institutions",
    operation_id = "createInstitution",
    tag = "institutions",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewInstitution,
    responses(
        (status = 201, description = "The new Institution", body = Institution),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The name is taken ignoring case (code institution_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes name_length, text_too_long, too_many_items, required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_institution(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewInstitution>, ApiError>,
) -> Result<(StatusCode, Json<Institution>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (institution, job) = institutions::create(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(institution)))
}

/// Replace an Institution's fields and its whole ordered member list, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (as for creating); 404 `institution_not_found`; 409 `institution_name_taken` or `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/institutions/{id}",
    operation_id = "updateInstitution",
    tag = "institutions",
    params(
        ("id" = Uuid, Path, description = "Institution id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = InstitutionUpdate,
    responses(
        (status = 200, description = "The edited Institution", body = Institution),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Institution (code institution_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Another Institution has the name, ignoring case (code institution_name_taken), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes name_length, text_too_long, too_many_items, required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_institution(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<InstitutionUpdate>, ApiError>,
) -> Result<Json<Institution>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = institution_id(id)?;
    let outcome = institutions::update(&state.db, user.id, id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete an Institution and its members, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `institution_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/institutions/{id}",
    operation_id = "deleteInstitution",
    tag = "institutions",
    params(
        ("id" = Uuid, Path, description = "Institution id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The Institution is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Institution (code institution_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_institution(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = institution_id(id)?;
    let job = institutions::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the Institutions in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current Institutions.
#[utoipa::path(
    put,
    path = "/admin/institutions/order",
    operation_id = "reorderInstitutions",
    tag = "institutions",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = InstitutionOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current Institutions (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_institutions(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<InstitutionOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let job = institutions::reorder(&state.db, user.id, &input.ids).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_institutions, create_institution))
        .routes(routes!(reorder_institutions))
        .routes(routes!(update_institution, delete_institution))
}
