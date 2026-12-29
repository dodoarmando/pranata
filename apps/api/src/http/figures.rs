//! The public figures (D-89). What may be shown lives in
//! [`crate::population::published`].

use axum::{Json, extract::State};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    error::Problem,
    population::{
        access::{Mode, Showing},
        published::{self, PublicPopulation},
    },
    writes,
};

const NOT_PUBLISHED: ApiError = ApiError::NotFound("population_not_published");

/// How many people and Families the Village has, as of the lock or the last Sent
/// month. Small figures are folded or hidden.
///
/// # Errors
/// 404 `village_not_initialized`; 404 `population_not_published`.
#[utoipa::path(
    get,
    path = "/public/population",
    operation_id = "getPublicPopulation",
    tag = "public",
    responses(
        (status = 200, description = "The figures", body = PublicPopulation),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized), or there are no figures to show: population data is off here, the database holds the other kind of data, or the Baseline is not locked (code population_not_published)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_population(
    State(state): State<AppState>,
) -> Result<Json<PublicPopulation>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Showing::Open(mode) = Showing::of(&state).await? else {
        return Err(NOT_PUBLISHED);
    };
    let figures = published::latest(&state.db).await?.ok_or(NOT_PUBLISHED)?;
    Ok(Json(published::publish(figures, mode == Mode::Demo)))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_public_population))
}
