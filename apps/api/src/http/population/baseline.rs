//! The lock of the Baseline. The rules live in [`crate::population::baseline`].

use axum::{Json, extract::State, http::StatusCode};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::today;
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::{json::ApiJson, purge::purge_now},
    population::{
        access::Population,
        baseline::{self, LockCheck, LockInput},
    },
};

/// What still stands in the way of the lock, and what is worth a look.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/population/baseline/check",
    operation_id = "getLockCheck",
    tag = "population",
    security(("session" = [])),
    responses(
        (status = 200, description = "What blocks the lock and what only warns", body = LockCheck),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_lock_check(
    State(state): State<AppState>,
    population: Population,
) -> Result<Json<LockCheck>, ApiError> {
    population.require(Permission::ResidentRead)?;
    baseline::check(&state.db, today(&state).await?)
        .await
        .map(Json)
}

/// Lock the data as the Baseline. From then on people and Families are never
/// deleted, and its public figures are shown, so the public cache is purged.
/// Needs Sudo Mode.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 409 `baseline_not_ready` or
/// `population_locked`; 422 `first_month_invalid`.
#[utoipa::path(
    post,
    path = "/admin/population/baseline",
    operation_id = "lockBaseline",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = LockInput,
    responses(
        (status = 204, description = "The Baseline is locked"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.write (code permission_denied), or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Something that getLockCheck lists still blocks (code baseline_not_ready), or the Baseline is locked already (code population_locked)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The first month is neither this one nor the next (code first_month_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn lock_baseline(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<LockInput>, ApiError>,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let now = state.clock.now();
    population.session.require_sudo(now)?;
    let ApiJson(input) = body?;
    let (actor, mode) = (population.user().id, population.mode);
    let today = today(&state).await?;
    let job = baseline::lock(&state.db, actor, mode, input, now, today).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Undo the lock, until the first change after it, then purge the public cache.
/// Needs Sudo Mode.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 409 `population_not_locked` or
/// `baseline_in_use`.
#[utoipa::path(
    post,
    path = "/admin/population/baseline/undo",
    operation_id = "undoLock",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    responses(
        (status = 204, description = "The data can be changed freely again"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.write (code permission_denied), or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), or something was recorded or a month stored since (code baseline_in_use)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn undo_lock(
    State(state): State<AppState>,
    population: Population,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    population.session.require_sudo(state.clock.now())?;
    let job = baseline::undo(&state.db, population.user().id, population.mode).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_lock_check))
        .routes(routes!(lock_baseline))
        .routes(routes!(undo_lock))
}
