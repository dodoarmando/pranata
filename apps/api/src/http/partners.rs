//! Partner routes. Reads need `content.write` or `content.publish`, writes
//! `content.publish`; the public list needs nothing. The rules live in
//! [`crate::partners`].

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
    ids::PartnerId,
    partners::{self, NewPartner, Partner, PartnerOrder, PartnerUpdate, PublicPartner},
};

const READ: [Permission; 2] = [Permission::ContentWrite, Permission::ContentPublish];

/// A malformed id names no Partner.
fn parse_id(path: Result<Path<Uuid>, PathRejection>) -> Result<PartnerId, ApiError> {
    path.map(|Path(id)| PartnerId(id))
        .map_err(|_| ApiError::NotFound("partner_not_found"))
}

/// Every Partner, in order.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/partners",
    operation_id = "listPartners",
    tag = "partners",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every Partner", body = Vec<Partner>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_partners(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<Partner>>, ApiError> {
    user.require_any(&READ)?;
    partners::list(&state.db).await.map(Json)
}

/// Add a Partner after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code `name_length` or `too_many_items`; field `url`, code `url_invalid`; or code `logo_not_ready`).
#[utoipa::path(
    post,
    path = "/admin/partners",
    operation_id = "createPartner",
    tag = "partners",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewPartner,
    responses(
        (status = 201, description = "The new Partner", body = Partner),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields, or too many items (code validation_failed; field codes name_length, url_invalid, too_many_items; or code logo_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_partner(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewPartner>, ApiError>,
) -> Result<(StatusCode, Json<Partner>), ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let (created, job) = partners::create(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Replace a Partner's fields, then purge the public cache unless nothing changed.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed`; 404 `partner_not_found`.
#[utoipa::path(
    patch,
    path = "/admin/partners/{id}",
    operation_id = "updatePartner",
    tag = "partners",
    params(
        ("id" = Uuid, Path, description = "Partner id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PartnerUpdate,
    responses(
        (status = 200, description = "The Partner as saved", body = Partner),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Partner (code partner_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes name_length, url_invalid, too_many_items; or code logo_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_partner(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<PartnerUpdate>, ApiError>,
) -> Result<Json<Partner>, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let id = parse_id(id)?;
    let outcome = partners::update(&state.db, user.id, id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete a Partner, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `partner_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/partners/{id}",
    operation_id = "deletePartner",
    tag = "partners",
    params(
        ("id" = Uuid, Path, description = "Partner id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The Partner is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Partner (code partner_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_partner(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let id = parse_id(id)?;
    let job = partners::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the Partners in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current ones.
#[utoipa::path(
    put,
    path = "/admin/partners/order",
    operation_id = "reorderPartners",
    tag = "partners",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = PartnerOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current ones (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_partners(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<PartnerOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    if let Some(job) = partners::reorder(&state.db, user.id, &input.ids).await? {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The Partners of the home page, in order.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
#[utoipa::path(
    get,
    path = "/public/partners",
    operation_id = "getPublicPartners",
    tag = "public",
    responses(
        (status = 200, description = "Every Partner, in order", body = Vec<PublicPartner>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_partners(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicPartner>>, ApiError> {
    partners::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_partners, create_partner))
        .routes(routes!(reorder_partners))
        .routes(routes!(update_partner, delete_partner))
        .routes(routes!(get_public_partners))
}
