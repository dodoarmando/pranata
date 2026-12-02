//! Announcement routes: the editor's create, read and update, and the public
//! list and detail. Moving an Announcement between statuses, deleting it and
//! changing its address are the shared routes of [`super::content`].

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
        announcements::{
            self, Announcement, AnnouncementUpdate, NewAnnouncement, PublicAnnouncementLookup,
            PublicAnnouncementSummary,
        },
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, content_id},
        json::ApiJson,
        purge::settle,
    },
    village, writes,
};

/// Today in the Village's time zone.
async fn today(state: &AppState) -> Result<time::Date, ApiError> {
    let zone = village::time_zone(&state.db).await?;
    Ok(announcements::today(zone, state.clock.now()))
}

/// Save a new Announcement as a Draft by the signed-in User.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `body`, codes `body_invalid`, `body_too_large`; fields `starts_on`, `ends_on`, code `invalid`; field `ends_on`, code `range_invalid`).
#[utoipa::path(
    post,
    path = "/admin/announcements",
    operation_id = "createAnnouncement",
    tag = "announcements",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewAnnouncement,
    responses(
        (status = 201, description = "The new Draft", body = Announcement),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, body_invalid, body_too_large, invalid, range_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_announcement(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewAnnouncement>, ApiError>,
) -> Result<(StatusCode, Json<Announcement>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let today = today(&state).await?;
    let created = announcements::create(&state.db, &Actor::from(&user), input, today).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// An Announcement for its editor.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/announcements/{id}",
    operation_id = "getAnnouncement",
    tag = "announcements",
    params(("id" = Uuid, Path, description = "Announcement id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Announcement", body = Announcement),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Announcement (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_announcement(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Announcement>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    let today = today(&state).await?;
    announcements::get(&state.db, &Actor::from(&user), id, today)
        .await
        .map(Json)
}

/// Replace every field of an Announcement. A Published one purges the public
/// cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/announcements/{id}",
    operation_id = "putAnnouncement",
    tag = "announcements",
    params(
        ("id" = Uuid, Path, description = "Announcement id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = AnnouncementUpdate,
    responses(
        (status = 200, description = "The saved Announcement", body = Announcement),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Announcement (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_announcement(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<AnnouncementUpdate>, ApiError>,
) -> Result<Json<Announcement>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let today = today(&state).await?;
    let outcome = announcements::update(&state.db, &Actor::from(&user), id, input, today).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The Announcements in effect today in the Village's time zone, newest start
/// first; the first is the home page bar's. The page cache's TTL (D-12)
/// bounds how late one appears or goes.
///
/// # Errors
/// 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/announcements",
    operation_id = "listPublicAnnouncements",
    tag = "public",
    responses(
        (status = 200, description = "The Published Announcements in effect", body = Vec<PublicAnnouncementSummary>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_public_announcements(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicAnnouncementSummary>>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let today = today(&state).await?;
    announcements::public_list(&state.db, today).await.map(Json)
}

/// The Announcement at an address while it is in effect, or the current
/// address of an old one (`moved`; the public site answers it with a 301,
/// D-25).
///
/// # Errors
/// 404 `not_found` or `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/announcements/{slug}",
    operation_id = "getPublicAnnouncement",
    tag = "public",
    params(("slug" = String, Path, description = "The Announcement's Slug")),
    responses(
        (status = 200, description = "The Announcement (result found), or its current Slug (result moved)", body = PublicAnnouncementLookup),
        (status = 404, description = "No Published Announcement in effect has or had this Slug (code not_found), or the Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_announcement(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<PublicAnnouncementLookup>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let own_host = state.config.public_origin.host_str().unwrap_or_default();
    let today = today(&state).await?;
    announcements::public_detail(&state.db, &slug, own_host, today)
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_announcement))
        .routes(routes!(get_announcement, put_announcement))
        .routes(routes!(list_public_announcements))
        .routes(routes!(get_public_announcement))
}
