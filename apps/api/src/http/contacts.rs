//! Important Contact routes: the editor's create, read and update, and the
//! public list by Contact Category. Moving a contact between statuses and
//! deleting it are the shared routes of [`super::content`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    auth::CurrentUser,
    content::{
        contacts::{
            self, ImportantContact, ImportantContactUpdate, NewImportantContact, PublicContactGroup,
        },
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, content_id},
        json::ApiJson,
        purge::settle,
    },
    writes,
};

/// Save a new Important Contact as a Draft by the signed-in User.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `phone`, code `phone_invalid`; field `description`, code `text_too_long`; field `contact_category_id`, code `contact_category_not_found`).
#[utoipa::path(
    post,
    path = "/admin/important-contacts",
    operation_id = "createImportantContact",
    tag = "contacts",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewImportantContact,
    responses(
        (status = 201, description = "The new Draft", body = ImportantContact),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, phone_invalid, text_too_long, contact_category_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_important_contact(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewImportantContact>, ApiError>,
) -> Result<(StatusCode, Json<ImportantContact>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let created = contacts::create(&state.db, &Actor::from(&user), input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// An Important Contact for its editor.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/important-contacts/{id}",
    operation_id = "getImportantContact",
    tag = "contacts",
    params(("id" = Uuid, Path, description = "Important Contact id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Important Contact", body = ImportantContact),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Important Contact (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_important_contact(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<ImportantContact>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    contacts::get(&state.db, &Actor::from(&user), id)
        .await
        .map(Json)
}

/// Replace every field of an Important Contact. A Published one purges the
/// public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating, and `required` for a missing `description`); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/important-contacts/{id}",
    operation_id = "putImportantContact",
    tag = "contacts",
    params(
        ("id" = Uuid, Path, description = "Important Contact id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ImportantContactUpdate,
    responses(
        (status = 200, description = "The saved Important Contact", body = ImportantContact),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Important Contact (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating, and required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_important_contact(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ImportantContactUpdate>, ApiError>,
) -> Result<Json<ImportantContact>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = contacts::update(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The Published Important Contacts by Contact Category, in the categories'
/// order and by name within one; categories without any are left out.
///
/// # Errors
/// 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/contacts",
    operation_id = "getPublicContacts",
    tag = "public",
    responses(
        (status = 200, description = "The Published Important Contacts, grouped by Contact Category", body = Vec<PublicContactGroup>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_contacts(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicContactGroup>>, ApiError> {
    writes::ensure_village(&state.db).await?;
    contacts::public_list(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_important_contact))
        .routes(routes!(get_important_contact, put_important_contact))
        .routes(routes!(get_public_contacts))
}
