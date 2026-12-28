//! Population routes, all under `/api/admin/population/`. Each handler takes
//! [`Population`] and checks its Permission before anything else.

use axum::{
    Json,
    extract::State,
    http::{HeaderValue, header},
    response::Response,
};
use time::Date;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    population::{
        access::Population,
        changes::Now,
        lists::PopulationLists,
        state::{self, PopulationStatus},
    },
    village,
};

mod baseline;
mod books;
mod changes;
mod families;
mod import;
mod months;
mod progress;
mod residents;
mod stays;

/// Now, and today's date in the Village's time zone.
async fn now(state: &AppState) -> Result<Now, ApiError> {
    let offset = village::time_zone(&state.db).await?.utc_offset();
    let at = state.clock.now();
    let today = at.to_offset(offset).date();
    Ok(Now { at, today })
}

/// Today's date in the Village's time zone.
async fn today(state: &AppState) -> Result<Date, ApiError> {
    Ok(now(state).await?.today)
}

/// Whose residents this Installation holds and whether the Baseline is locked.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/population/status",
    operation_id = "getPopulationStatus",
    tag = "population",
    security(("session" = [])),
    responses(
        (status = 200, description = "The mode and the lock", body = PopulationStatus),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_population_status(
    State(state): State<AppState>,
    population: Population,
) -> Result<Json<PopulationStatus>, ApiError> {
    population.require(Permission::ResidentRead)?;
    Ok(Json(state::status(&state.db, population.mode).await?))
}

/// The lists of the family card, in Dukcapil's order.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/population/lists",
    operation_id = "getPopulationLists",
    tag = "population",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every list", body = PopulationLists),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_population_lists(
    population: Population,
) -> Result<Json<PopulationLists>, ApiError> {
    population.require(Permission::ResidentRead)?;
    Ok(Json(PopulationLists::all()))
}

/// Nothing about residents is kept by a browser or a proxy, refusals
/// included.
async fn no_store(mut response: Response) -> Response {
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_population_status))
        .routes(routes!(get_population_lists))
        .merge(baseline::router())
        .merge(books::router())
        .merge(changes::router())
        .merge(families::router())
        .merge(import::router())
        .merge(months::router())
        .merge(progress::router())
        .merge(residents::router())
        .merge(stays::router())
        // Stays last, so it covers every route above.
        .route_layer(axum::middleware::map_response(no_store))
}
