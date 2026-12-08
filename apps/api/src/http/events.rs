//! Event routes: the editor's create, read, update, cancel and reinstate, and
//! the public list and detail. Moving an Event between statuses, deleting it
//! and changing its address are the shared routes of [`super::content`].

use axum::{
    Json,
    extract::{Path, Query, State, rejection::PathRejection, rejection::QueryRejection},
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    auth::CurrentUser,
    content::{
        self,
        events::{
            self, Event, EventCancellation, EventUpdate, NewEvent, PublicEventLookup,
            PublicEventPage, When,
        },
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, ContentTransition, content_id},
        json::ApiJson,
        purge::settle,
    },
    ids::CategoryId,
    writes::{self, invalid},
};

/// Save a new Event as a Draft by the signed-in User.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `body`, codes `body_invalid`, `body_too_large`; field `location`, code `location_length`; field `ends_at`, code `range_invalid`; field `category_id`, code `category_not_found`; field `cover_asset_id`, code `photo_not_image`).
#[utoipa::path(
    post,
    path = "/admin/events",
    operation_id = "createEvent",
    tag = "events",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewEvent,
    responses(
        (status = 201, description = "The new Draft", body = Event),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, body_invalid, body_too_large, location_length, range_invalid, category_not_found, photo_not_image)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_event(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewEvent>, ApiError>,
) -> Result<(StatusCode, Json<Event>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let created = events::create(&state.db, &Actor::from(&user), input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// An Event for its editor.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/events/{id}",
    operation_id = "getEvent",
    tag = "events",
    params(("id" = Uuid, Path, description = "Event id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Event", body = Event),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Event (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_event(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Event>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    events::get(&state.db, &Actor::from(&user), id)
        .await
        .map(Json)
}

/// Replace every field of an Event; a cancellation stays. A Published Event
/// purges the public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating, and `required` for a missing `category_id` or `cover_asset_id`); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/events/{id}",
    operation_id = "putEvent",
    tag = "events",
    params(
        ("id" = Uuid, Path, description = "Event id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = EventUpdate,
    responses(
        (status = 200, description = "The saved Event", body = Event),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Event (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating, and required), or the cover is not a ready image (code cover_not_ready, Published Event)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_event(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<EventUpdate>, ApiError>,
) -> Result<Json<Event>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = events::update(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Cancel an Event. It stays in the public lists, marked as cancelled (D-26).
/// The edit rules apply; a Published Event purges the public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (field `note`, code `text_too_long`); 404 `content_not_found`; 409 `event_cancelled` or `stale_write`.
#[utoipa::path(
    post,
    path = "/admin/events/{id}/cancel",
    operation_id = "cancelEvent",
    tag = "events",
    params(
        ("id" = Uuid, Path, description = "Event id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = EventCancellation,
    responses(
        (status = 200, description = "The Event, now cancelled", body = Event),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Event (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Event is already cancelled (code event_cancelled), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The note is too long (code validation_failed; field note, code text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn cancel_event(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<EventCancellation>, ApiError>,
) -> Result<Json<Event>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = events::cancel(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Take an Event's cancellation back. The edit rules apply; a Published Event
/// purges the public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 404 `content_not_found`; 409 `event_not_cancelled` or `stale_write`.
#[utoipa::path(
    post,
    path = "/admin/events/{id}/reinstate",
    operation_id = "reinstateEvent",
    tag = "events",
    params(
        ("id" = Uuid, Path, description = "Event id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ContentTransition,
    responses(
        (status = 200, description = "The Event, no longer cancelled", body = Event),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Event (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Event is not cancelled (code event_not_cancelled), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reinstate_event(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContentTransition>, ApiError>,
) -> Result<Json<Event>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = events::reinstate(&state.db, &Actor::from(&user), id, input.updated_at).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The filters of the public list. Empty text counts as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicEventsQuery {
    /// `upcoming` (not over yet, the default) or `past`.
    #[param(value_type = Option<When>)]
    when: Option<String>,
    /// Only this Category.
    category: Option<String>,
    /// From 1; 9 events per page.
    page: Option<String>,
}

/// Published Events: upcoming ones by start, earliest first; past ones latest
/// start first. Cancelled ones stay, marked as cancelled (D-26).
///
/// # Errors
/// 404 `village_not_initialized` (checked first); 422 `validation_failed` (fields `when`, `category`, `page`, code `invalid`).
#[utoipa::path(
    get,
    path = "/public/events",
    operation_id = "listPublicEvents",
    tag = "public",
    params(PublicEventsQuery),
    responses(
        (status = 200, description = "A page of published Events and their total", body = PublicEventPage),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter (code validation_failed; field code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_public_events(
    State(state): State<AppState>,
    query: Result<Query<PublicEventsQuery>, QueryRejection>,
) -> Result<Json<PublicEventPage>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let when = match query
        .when
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        None => When::Upcoming,
        Some(text) => When::parse(text)
            .ok_or_else(|| ApiError::Validation(vec![invalid("when", "invalid")]))?,
    };
    let category = query
        .category
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| {
            Uuid::parse_str(text)
                .map(CategoryId)
                .map_err(|_| ApiError::Validation(vec![invalid("category", "invalid")]))
        })
        .transpose()?;
    let page = content::page_number(query.page.as_deref())?;
    events::public_list(&state.db, when, category, page, state.clock.now())
        .await
        .map(Json)
}

/// The published Event at an address, or the current address of an old one
/// (`moved`; the public site answers it with a 301, D-25).
///
/// # Errors
/// 404 `not_found` or `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/events/{slug}",
    operation_id = "getPublicEvent",
    tag = "public",
    params(("slug" = String, Path, description = "The Event's Slug")),
    responses(
        (status = 200, description = "The Event (result found), or its current Slug (result moved)", body = PublicEventLookup),
        (status = 404, description = "No published Event has or had this Slug (code not_found), or the Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_event(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<PublicEventLookup>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let own_host = state.config.public_origin.host_str().unwrap_or_default();
    events::public_detail(&state.db, &slug, own_host)
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_event))
        .routes(routes!(get_event, put_event))
        .routes(routes!(cancel_event))
        .routes(routes!(reinstate_event))
        .routes(routes!(list_public_events))
        .routes(routes!(get_public_event))
}
