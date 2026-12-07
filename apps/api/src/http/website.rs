//! Routes of the home page's single-record contents: the Home Hero. Reads need
//! `content.write` or `content.publish`, writes `content.publish`. The rules live in
//! [`crate::website`].

use axum::{Json, extract::State};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{json::ApiJson, purge::settle},
    website::hero::{self, HomeHero, HomeHeroUpdate},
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

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_home_hero, put_home_hero))
}
