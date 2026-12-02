//! Routes every workflow kind shares: the admin list, the moves between
//! statuses, deletion and Slug changes (D-23, D-25, D-31). Each needs
//! `content.write` or `content.publish`; the rules live in [`crate::content`].

use axum::{
    Json,
    extract::{Path, Query, State, rejection::PathRejection, rejection::QueryRejection},
    http::StatusCode,
};
use serde::Deserialize;
use time::{Date, OffsetDateTime};
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::{CurrentUser, session::AuthSession},
    content::{
        self, ContentKind, ContentList, ContentStatus, ContentSummary, ListFilter, PageMenu,
        announcements::{self, Effect},
        documents,
        events::When,
        workflow::{Actor, Transition},
    },
    error::Problem,
    http::{
        json::ApiJson,
        purge::{purge_now, settle},
    },
    ids::ContentId,
    village,
    writes::invalid,
};

/// Either Permission reads the lists and creates items (D-23).
pub const CONTENT: [Permission; 2] = [Permission::ContentWrite, Permission::ContentPublish];

/// A malformed id names no item.
///
/// # Errors
/// 404 `content_not_found`.
pub fn content_id(path: Result<Path<Uuid>, PathRejection>) -> Result<ContentId, ApiError> {
    path.map(|Path(id)| ContentId(id))
        .map_err(|_| ApiError::NotFound("content_not_found"))
}

/// The filters of `listContent`. Empty text counts as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ContentQuery {
    /// The kind of the items listed.
    // Read as text, so an unknown value answers 422 rather than 400.
    #[param(required = true, value_type = ContentKind)]
    kind: Option<String>,
    /// Only this status; every status when absent.
    #[param(value_type = Option<ContentStatus>)]
    status: Option<String>,
    /// Part of the title, ignoring case.
    q: Option<String>,
    /// `true` keeps only the signed-in User's items.
    #[param(value_type = Option<bool>)]
    mine: Option<String>,
    /// Announcements only: `upcoming` starts after today, `current` is in
    /// effect today, `ended` ended before today (the Village's time zone).
    #[param(value_type = Option<Effect>)]
    effect: Option<String>,
    /// Events only: `upcoming` is not over yet (`ends_at` from now on), `past`
    /// is over.
    #[param(value_type = Option<When>)]
    when: Option<String>,
    /// Pages only: the menu they sit under (`profile`, `government`,
    /// `village_data`, `information`); they are then listed in its order.
    #[param(value_type = Option<PageMenu>)]
    menu: Option<String>,
    /// Transparency Documents only: the fiscal year, 2000 to 2100.
    #[param(value_type = Option<i64>, minimum = 2000, maximum = 2100)]
    year: Option<String>,
    /// From 1; 20 items per page.
    #[param(value_type = Option<i64>, minimum = 1)]
    page: Option<String>,
}

fn present(value: Option<&String>) -> Option<&str> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
}

fn filter_from(
    query: &ContentQuery,
    today: Date,
    now: OffsetDateTime,
) -> Result<ListFilter, ApiError> {
    let mut errors = Vec::new();
    let kind = match present(query.kind.as_ref()) {
        None => {
            errors.push(invalid("kind", "required"));
            None
        }
        Some(text) => {
            let kind = ContentKind::parse(text);
            if kind.is_none() {
                errors.push(invalid("kind", "invalid"));
            }
            kind
        }
    };
    let status = present(query.status.as_ref()).and_then(|text| {
        let status = ContentStatus::parse(text);
        if status.is_none() {
            errors.push(invalid("status", "invalid"));
        }
        status
    });
    let mine = match present(query.mine.as_ref()) {
        None | Some("false") => false,
        Some("true") => true,
        Some(_) => {
            errors.push(invalid("mine", "invalid"));
            false
        }
    };
    let effect = present(query.effect.as_ref()).and_then(|text| {
        let effect = Effect::parse(text);
        if effect.is_none() {
            errors.push(invalid("effect", "invalid"));
        }
        effect
    });
    let when = present(query.when.as_ref()).and_then(|text| {
        let when = When::parse(text);
        if when.is_none() {
            errors.push(invalid("when", "invalid"));
        }
        when
    });
    let menu = present(query.menu.as_ref()).and_then(|text| {
        let menu = PageMenu::parse(text);
        if menu.is_none() {
            errors.push(invalid("menu", "invalid"));
        }
        menu
    });
    let year = present(query.year.as_ref()).and_then(|text| {
        documents::parse_year("year", text)
            .map_err(|error| errors.push(error))
            .ok()
    });
    let page = content::page_number(query.page.as_deref()).unwrap_or_else(|_| {
        errors.push(invalid("page", "invalid"));
        1
    });
    match kind {
        Some(kind) if errors.is_empty() => Ok(ListFilter {
            kind,
            status,
            q: present(query.q.as_ref()).map(str::to_owned),
            mine,
            effect,
            today,
            when,
            now,
            menu,
            year,
            page,
        }),
        _ => Err(ApiError::Validation(errors)),
    }
}

/// A page of items of one kind, newest change first.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `kind`, codes `required`, `invalid`; fields `status`, `mine`, `effect`, `when`, `menu`, `page`, code `invalid`; field `year`, code `year_invalid`).
#[utoipa::path(
    get,
    path = "/admin/content",
    operation_id = "listContent",
    tag = "content",
    params(ContentQuery),
    security(("session" = [])),
    responses(
        (status = 200, description = "A page of items, the total and the count per status for the kind and the title filter", body = ContentList),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Missing kind or an invalid filter (code validation_failed; field codes required, invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_content(
    State(state): State<AppState>,
    user: CurrentUser,
    query: Result<Query<ContentQuery>, QueryRejection>,
) -> Result<Json<ContentList>, ApiError> {
    user.require_any(&CONTENT)?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let zone = village::time_zone(&state.db).await?;
    let now = state.clock.now();
    let filter = filter_from(&query, announcements::today(zone, now), now)?;
    content::list(&state.db, &Actor::from(&user), &filter)
        .await
        .map(Json)
}

/// The version of the item the move applies to.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentTransition {
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

async fn move_item(
    state: &AppState,
    user: &CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContentTransition>, ApiError>,
    t: Transition,
) -> Result<Json<ContentSummary>, ApiError> {
    match t {
        Transition::Submit | Transition::Withdraw => user.require_any(&CONTENT)?,
        Transition::Publish | Transition::Unpublish => user.require(Permission::ContentPublish)?,
    }
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = content::transition(state, &Actor::from(user), id, t, input.updated_at).await?;
    Ok(Json(settle(state, outcome).await))
}

/// Submit a Draft for publishing. Only its author may.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 404 `content_not_found`; 409 `invalid_transition` or `stale_write`.
#[utoipa::path(
    post,
    path = "/admin/content/{id}/submit",
    operation_id = "submitContent",
    tag = "content",
    params(
        ("id" = Uuid, Path, description = "Item id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ContentTransition,
    responses(
        (status = 200, description = "The item, now Submitted", body = ContentSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the item is someone else's (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The item is not a Draft (code invalid_transition), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn submit_content(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContentTransition>, ApiError>,
) -> Result<Json<ContentSummary>, ApiError> {
    move_item(&state, &user, id, body, Transition::Submit).await
}

/// Take a Submitted item back to Draft. Its author or a publisher may.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 404 `content_not_found`; 409 `invalid_transition` or `stale_write`.
#[utoipa::path(
    post,
    path = "/admin/content/{id}/withdraw",
    operation_id = "withdrawContent",
    tag = "content",
    params(
        ("id" = Uuid, Path, description = "Item id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ContentTransition,
    responses(
        (status = 200, description = "The item, now a Draft", body = ContentSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the item is someone else's (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The item is not Submitted (code invalid_transition), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn withdraw_content(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContentTransition>, ApiError>,
) -> Result<Json<ContentSummary>, ApiError> {
    move_item(&state, &user, id, body, Transition::Withdraw).await
}

/// Publish a Draft or Submitted item, then purge the public cache. The first
/// publish fixes the Slug (D-25).
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`; 409 `invalid_transition` or `stale_write`; 422 when the kind's publish check fails (`validation_failed` with field `body`, code `body_required`; `cover_not_ready`).
#[utoipa::path(
    post,
    path = "/admin/content/{id}/publish",
    operation_id = "publishContent",
    tag = "content",
    params(
        ("id" = Uuid, Path, description = "Item id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ContentTransition,
    responses(
        (status = 200, description = "The item, now Published", body = ContentSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The item is already Published (code invalid_transition), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The item is not ready (code validation_failed with field body, code body_required; or code cover_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn publish_content(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContentTransition>, ApiError>,
) -> Result<Json<ContentSummary>, ApiError> {
    move_item(&state, &user, id, body, Transition::Publish).await
}

/// Take a Published item back to Draft, then purge the public cache. Its Slug
/// stays (D-25).
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`; 409 `invalid_transition` or `stale_write`.
#[utoipa::path(
    post,
    path = "/admin/content/{id}/unpublish",
    operation_id = "unpublishContent",
    tag = "content",
    params(
        ("id" = Uuid, Path, description = "Item id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ContentTransition,
    responses(
        (status = 200, description = "The item, now a Draft", body = ContentSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The item is not Published (code invalid_transition), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn unpublish_content(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContentTransition>, ApiError>,
) -> Result<Json<ContentSummary>, ApiError> {
    move_item(&state, &user, id, body, Transition::Unpublish).await
}

/// Delete an item with its details and redirects. A Published item needs a
/// publisher in Sudo Mode (D-31) and purges the public cache.
///
/// # Errors
/// 403 `permission_denied`, `content_not_editable` or `sudo_required`; 404 `content_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/content/{id}",
    operation_id = "deleteContent",
    tag = "content",
    params(
        ("id" = Uuid, Path, description = "Item id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The item is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), the User may not delete it (code content_not_editable), or the item is Published and Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_content(
    State(state): State<AppState>,
    session: AuthSession,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    session.user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    // Whether Sudo is needed depends on the item's status, read under its lock.
    let sudo = session.require_sudo(state.clock.now());
    let actor = Actor::from(&session.user);
    if let Some(job) = content::delete(&state, &actor, id, sudo).await? {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The new Slug of an item.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SlugChange {
    /// Lower-case letters and digits in words joined by single dashes, at
    /// most 80 characters.
    pub slug: String,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Give a published item a new address; the old one redirects to it (D-25).
/// Purges the public cache while the item is Published.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `slug`, code `slug_invalid`); 404 `content_not_found`, also for a kind without addresses; 409 `stale_write`, `slug_taken` or `slug_not_fixed`.
#[utoipa::path(
    put,
    path = "/admin/content/{id}/slug",
    operation_id = "changeContentSlug",
    tag = "content",
    params(
        ("id" = Uuid, Path, description = "Item id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = SlugChange,
    responses(
        (status = 200, description = "The item with its new Slug", body = ContentSummary),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such item, or its kind has no address (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write), another item has or had the Slug (code slug_taken), or the item was never published (code slug_not_fixed)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Not a valid Slug (code validation_failed; field slug, code slug_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn change_content_slug(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<SlugChange>, ApiError>,
) -> Result<Json<ContentSummary>, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = content::change_slug(
        &state.db,
        &Actor::from(&user),
        id,
        &input.slug,
        input.updated_at,
    )
    .await?;
    Ok(Json(settle(&state, outcome).await))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_content))
        .routes(routes!(delete_content))
        .routes(routes!(submit_content))
        .routes(routes!(withdraw_content))
        .routes(routes!(publish_content))
        .routes(routes!(unpublish_content))
        .routes(routes!(change_content_slug))
}
