//! Quick Link routes. Reads need `content.write` or `content.publish`, writes
//! `content.publish`; the public list needs nothing. The rules live in
//! [`crate::quick_links`].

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
    ids::QuickLinkId,
    quick_links::{
        self, NewQuickLink, PublicQuickLink, QuickLink, QuickLinkOrder, QuickLinkUpdate,
    },
};

const READ: [Permission; 2] = [Permission::ContentWrite, Permission::ContentPublish];

/// A malformed id names no Quick Link.
fn parse_id(path: Result<Path<Uuid>, PathRejection>) -> Result<QuickLinkId, ApiError> {
    path.map(|Path(id)| QuickLinkId(id))
        .map_err(|_| ApiError::NotFound("quick_link_not_found"))
}

/// Every Quick Link, in order.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/quick-links",
    operation_id = "listQuickLinks",
    tag = "quick_links",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every Quick Link", body = Vec<QuickLink>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_quick_links(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<QuickLink>>, ApiError> {
    user.require_any(&READ)?;
    quick_links::list(&state.db).await.map(Json)
}

/// Add a Quick Link after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `label`, codes `required`, `text_too_long`, `too_many_items`; field `target`, code `link_target_invalid`).
#[utoipa::path(
    post,
    path = "/admin/quick-links",
    operation_id = "createQuickLink",
    tag = "quick_links",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewQuickLink,
    responses(
        (status = 201, description = "The new Quick Link", body = QuickLink),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields, or too many items (code validation_failed; field codes required, text_too_long, too_many_items, link_target_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_quick_link(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewQuickLink>, ApiError>,
) -> Result<(StatusCode, Json<QuickLink>), ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let (created, job) = quick_links::create(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Replace a Quick Link's fields, then purge the public cache unless nothing changed.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed`; 404 `quick_link_not_found`.
#[utoipa::path(
    patch,
    path = "/admin/quick-links/{id}",
    operation_id = "updateQuickLink",
    tag = "quick_links",
    params(
        ("id" = Uuid, Path, description = "Quick Link id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = QuickLinkUpdate,
    responses(
        (status = 200, description = "The Quick Link as saved", body = QuickLink),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Quick Link (code quick_link_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes required, text_too_long, too_many_items, link_target_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_quick_link(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<QuickLinkUpdate>, ApiError>,
) -> Result<Json<QuickLink>, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let id = parse_id(id)?;
    let outcome = quick_links::update(&state.db, user.id, id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete a Quick Link, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `quick_link_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/quick-links/{id}",
    operation_id = "deleteQuickLink",
    tag = "quick_links",
    params(
        ("id" = Uuid, Path, description = "Quick Link id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The Quick Link is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Quick Link (code quick_link_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_quick_link(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let id = parse_id(id)?;
    let job = quick_links::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the Quick Links in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current ones.
#[utoipa::path(
    put,
    path = "/admin/quick-links/order",
    operation_id = "reorderQuickLinks",
    tag = "quick_links",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = QuickLinkOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current ones (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_quick_links(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<QuickLinkOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    if let Some(job) = quick_links::reorder(&state.db, user.id, &input.ids).await? {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The Quick Links of the home page, in order.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
#[utoipa::path(
    get,
    path = "/public/quick-links",
    operation_id = "getPublicQuickLinks",
    tag = "public",
    responses(
        (status = 200, description = "Every Quick Link, in order", body = Vec<PublicQuickLink>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_quick_links(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicQuickLink>>, ApiError> {
    quick_links::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_quick_links, create_quick_link))
        .routes(routes!(reorder_quick_links))
        .routes(routes!(update_quick_link, delete_quick_link))
        .routes(routes!(get_public_quick_links))
}
