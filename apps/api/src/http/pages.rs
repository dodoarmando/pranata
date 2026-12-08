//! Page routes: the editor's create, read and update, the reorder of a menu,
//! and the public navigation and detail. Moving a Page between statuses,
//! deleting it and changing its address are the shared routes of
//! [`super::content`].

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
    content::{
        pages::{self, NewPage, Page, PageOrder, PageUpdate, PublicPageLink, PublicPageLookup},
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, content_id},
        json::ApiJson,
        purge::{purge_now, settle},
    },
    writes,
};

/// Save a new Page as a Draft by the signed-in User, last in its menu.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `body`, codes `body_invalid`, `body_too_large`; field `parent_menu`, code `invalid`).
#[utoipa::path(
    post,
    path = "/admin/pages",
    operation_id = "createPage",
    tag = "pages",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewPage,
    responses(
        (status = 201, description = "The new Draft", body = Page),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, body_invalid, body_too_large, invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_page(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewPage>, ApiError>,
) -> Result<(StatusCode, Json<Page>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let created = pages::create(&state.db, &Actor::from(&user), input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// A Page for its editor.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/pages/{id}",
    operation_id = "getPage",
    tag = "pages",
    params(("id" = Uuid, Path, description = "Page id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Page", body = Page),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Page (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_page(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Page>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    pages::get(&state.db, &Actor::from(&user), id)
        .await
        .map(Json)
}

/// Replace every field of a Page; a change of menu places it last in the new
/// one. A Published one purges the public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/pages/{id}",
    operation_id = "putPage",
    tag = "pages",
    params(
        ("id" = Uuid, Path, description = "Page id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PageUpdate,
    responses(
        (status = 200, description = "The saved Page", body = Page),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Page (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating, and body_required for a Published Page without body text)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_page(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<PageUpdate>, ApiError>,
) -> Result<Json<Page>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = pages::update(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Put the Pages of a menu in the submitted order, then purge the public
/// cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `parent_menu`, code `invalid`) or `order_mismatch` unless `ids` is exactly the Pages of the menu.
#[utoipa::path(
    put,
    path = "/admin/pages/order",
    operation_id = "reorderPages",
    tag = "pages",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = PageOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Unknown menu (code validation_failed, field parent_menu, code invalid), or the list is not exactly the Pages of the menu (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_pages(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<PageOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    if let Some(job) = pages::reorder(&state.db, user.id, &input).await? {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The Published Pages for the navigation, by menu in the fixed menu order
/// (`profile`, `government`, `village_data`, `information`), then by position.
///
/// # Errors
/// 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/pages",
    operation_id = "listPublicPages",
    tag = "public",
    responses(
        (status = 200, description = "The Published Pages, in navigation order", body = Vec<PublicPageLink>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_public_pages(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicPageLink>>, ApiError> {
    writes::ensure_village(&state.db).await?;
    pages::public_list(&state.db).await.map(Json)
}

/// The Page at an address, or the current address of an old one (`moved`; the
/// public site answers it with a 301, D-25). The address does not depend on
/// the Page's menu.
///
/// # Errors
/// 404 `not_found` or `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/pages/{slug}",
    operation_id = "getPublicPage",
    tag = "public",
    params(("slug" = String, Path, description = "The Page's Slug")),
    responses(
        (status = 200, description = "The Page (result found), or its current Slug (result moved)", body = PublicPageLookup),
        (status = 404, description = "No Published Page has or had this Slug (code not_found), or the Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_page(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<PublicPageLookup>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let own_host = state.config.public_origin.host_str().unwrap_or_default();
    pages::public_detail(&state.db, &slug, own_host)
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_page))
        .routes(routes!(reorder_pages))
        .routes(routes!(get_page, put_page))
        .routes(routes!(list_public_pages))
        .routes(routes!(get_public_page))
}
