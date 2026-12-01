use axum::{Json, extract::State};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{json::ApiJson, purge::purge_now},
    village::{
        self,
        profile::{self, Profile, ProfileUpdate},
        settings::{self, VillageSettings, VillageSettingsUpdate},
    },
};

/// The Village profile shown on the public site.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
#[utoipa::path(
    get,
    path = "/public/village",
    operation_id = "getPublicVillage",
    tag = "public",
    responses(
        (status = 200, description = "The Village profile", body = village::VillageProfile),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = crate::error::Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_village(
    State(state): State<AppState>,
) -> Result<Json<village::VillageProfile>, ApiError> {
    village::get(&state.db)
        .await?
        .map(Json)
        .ok_or(ApiError::NotFound("village_not_initialized"))
}

/// The editable part of the Village profile.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
#[utoipa::path(
    get,
    path = "/admin/village/profile",
    operation_id = "getVillageProfile",
    tag = "village",
    security(("session" = [])),
    responses(
        (status = 200, description = "The overview and hero photo", body = Profile),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_village_profile(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Profile>, ApiError> {
    user.require(Permission::VillageManage)?;
    profile::get(&state.db).await.map(Json)
}

/// Replace the overview, hero photo, vision, missions and `RPJMDes` period, then
/// purge the public cache.
///
/// # Errors
/// 409 `stale_write`; 422 `validation_failed` (fields `overview`, `vision`,
/// `missions`, `rpjmdes`) or
/// `hero_not_ready`; 404 `village_not_initialized`.
#[utoipa::path(
    put,
    path = "/admin/village/profile",
    operation_id = "putVillageProfile",
    tag = "village",
    security(("session" = [])),
    request_body = ProfileUpdate,
    responses(
        (status = 200, description = "The saved profile", body = Profile),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The profile changed since it was read (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid overview (code validation_failed, with field errors) or a hero that is not a ready image (code hero_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_village_profile(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<ProfileUpdate>, ApiError>,
) -> Result<Json<Profile>, ApiError> {
    // The Permission comes before the body: a User without it never learns
    // whether the request was well formed.
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (saved, purge_job) = profile::update(&state.db, user.id, input).await?;
    purge_now(&state, purge_job).await;
    Ok(Json(saved))
}

/// The Village's own choices, as the editor sees them.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
#[utoipa::path(
    get,
    path = "/admin/village/settings",
    operation_id = "getVillageSettings",
    tag = "village",
    security(("session" = [])),
    responses(
        (status = 200, description = "The Village settings", body = VillageSettings),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_village_settings(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<VillageSettings>, ApiError> {
    user.require(Permission::VillageManage)?;
    settings::get(&state.db).await.map(Json)
}

/// Replace the Village settings, then purge the public cache.
///
/// # Errors
/// 409 `stale_write` or `region_levels_in_use`; 422 `validation_failed` (with
/// field errors) or `logo_not_ready`; 404 `village_not_initialized`.
#[utoipa::path(
    put,
    path = "/admin/village/settings",
    operation_id = "putVillageSettings",
    tag = "village",
    security(("session" = [])),
    request_body = VillageSettingsUpdate,
    responses(
        (status = 200, description = "The saved settings", body = VillageSettings),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The settings changed since they were read (code stale_write), or the RW level changed while RWs or RTs exist (code region_levels_in_use)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed, with field errors) or a logo that is not a ready image (code logo_not_ready)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_village_settings(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<VillageSettingsUpdate>, ApiError>,
) -> Result<Json<VillageSettings>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (saved, purge_job) = settings::update(&state.db, user.id, input).await?;
    purge_now(&state, purge_job).await;
    Ok(Json(saved))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_public_village))
        .routes(routes!(get_village_profile, put_village_profile))
        .routes(routes!(get_village_settings, put_village_settings))
}
