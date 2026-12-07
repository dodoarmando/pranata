//! Routes of the home page's single-record contents: the Home Hero and the
//! Head's Welcome. Reads need `content.write` or `content.publish`, writes
//! `content.publish`; the public welcome needs nothing. The rules live in
//! [`crate::website`].

use axum::{Json, extract::State};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{json::ApiJson, purge::settle},
    website::{
        hero::{self, HomeHero, HomeHeroUpdate},
        welcome::{self, HeadsWelcome, HeadsWelcomeUpdate, PublicWelcome},
    },
};

const READ: [Permission; 2] = [Permission::ContentWrite, Permission::ContentPublish];

/// The Home Hero as the editor sees it.
///
/// # Errors
/// 403 `permission_denied`; 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/admin/home-hero",
    operation_id = "getHomeHero",
    tag = "website",
    security(("session" = [])),
    responses(
        (status = 200, description = "The Home Hero", body = HomeHero),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_home_hero(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<HomeHero>, ApiError> {
    user.require_any(&READ)?;
    hero::get(&state.db).await.map(Json)
}

/// Replace the Home Hero, then purge the public cache unless nothing changed.
///
/// # Errors
/// 403 `permission_denied`; 409 `stale_write`; 422 `validation_failed` (fields
/// `photo_asset_id`, `heading`, `lead`, `button_label`, `button_target`; codes
/// `required`, `text_too_long`, `button_incomplete`, `link_target_invalid`) or
/// `hero_not_ready`; 404 `village_not_initialized`.
#[utoipa::path(
    put,
    path = "/admin/home-hero",
    operation_id = "putHomeHero",
    tag = "website",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = HomeHeroUpdate,
    responses(
        (status = 200, description = "The saved Home Hero", body = HomeHero),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Home Hero changed since it was read (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes required, text_too_long, button_incomplete, link_target_invalid) or a photo that is not a ready image (code hero_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_home_hero(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<HomeHeroUpdate>, ApiError>,
) -> Result<Json<HomeHero>, ApiError> {
    // The Permission comes before the body: a User without it never learns
    // whether the request was well formed.
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let outcome = hero::update(&state.db, user.id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The Head's Welcome as the editor sees it, with its signer and, when the
/// signer needs replacing, a warning.
///
/// # Errors
/// 403 `permission_denied`; 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/admin/welcome",
    operation_id = "getHeadsWelcome",
    tag = "website",
    security(("session" = [])),
    responses(
        (status = 200, description = "The Head's Welcome", body = HeadsWelcome),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_heads_welcome(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<HeadsWelcome>, ApiError> {
    user.require_any(&READ)?;
    welcome::get(&state.db).await.map(Json)
}

/// Replace the Head's Welcome, then purge the public cache unless nothing
/// changed.
///
/// # Errors
/// 403 `permission_denied`; 409 `stale_write`; 422 `validation_failed` (fields
/// `text`, `portrait_asset_id`; codes `required`, `text_too_long`) or
/// `photo_not_ready`; 404 `village_not_initialized`.
#[utoipa::path(
    put,
    path = "/admin/welcome",
    operation_id = "putHeadsWelcome",
    tag = "website",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = HeadsWelcomeUpdate,
    responses(
        (status = 200, description = "The saved Head's Welcome", body = HeadsWelcome),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The welcome changed since it was read (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes required, text_too_long) or a portrait that is not a ready image (code photo_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_heads_welcome(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<HeadsWelcomeUpdate>, ApiError>,
) -> Result<Json<HeadsWelcome>, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let outcome = welcome::update(&state.db, user.id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The Head's Welcome of the home page.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run, 404
/// `welcome_empty` when there is no text.
#[utoipa::path(
    get,
    path = "/public/welcome",
    operation_id = "getPublicWelcome",
    tag = "public",
    responses(
        (status = 200, description = "The Head's Welcome", body = PublicWelcome),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized) or the welcome has no text (code welcome_empty)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_welcome(
    State(state): State<AppState>,
) -> Result<Json<PublicWelcome>, ApiError> {
    welcome::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_home_hero, put_home_hero))
        .routes(routes!(get_heads_welcome, put_heads_welcome))
        .routes(routes!(get_public_welcome))
}
