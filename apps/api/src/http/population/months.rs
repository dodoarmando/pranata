//! The months of the Monthly Recap; see [`crate::population::months`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::today;
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    population::{
        access::Population,
        months::{self, MonthDetail, MonthLine},
        recap::Month,
    },
};

/// The month in a path. Whatever is not one is not found.
pub(super) fn path_month(month: Result<Path<String>, PathRejection>) -> Result<Month, ApiError> {
    month
        .ok()
        .and_then(|Path(month)| Month::parse(&month))
        .ok_or(ApiError::NotFound("month_not_found"))
}

/// Every month since the Baseline was locked, the latest first, with its state
/// and how many people and Families there are at its end. Empty before the lock.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/population/months",
    operation_id = "listMonths",
    tag = "population",
    security(("session" = [])),
    responses(
        (status = 200, description = "The months", body = Vec<MonthLine>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_months(
    State(state): State<AppState>,
    population: Population,
) -> Result<Json<Vec<MonthLine>>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let today = today(&state).await?;
    Ok(Json(months::list(&state.db, today).await?))
}

/// The figures of one month: computed while it is open, and as they were stored
/// after that.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `month_not_found`.
#[utoipa::path(
    get,
    path = "/admin/population/months/{month}",
    operation_id = "getMonth",
    tag = "population",
    params(("month" = String, Path, description = "The month as YYYY-MM", example = "2027-01")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The month", body = MonthDetail),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not a month that the recap has (code month_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_month(
    State(state): State<AppState>,
    population: Population,
    month: Result<Path<String>, PathRejection>,
) -> Result<Json<MonthDetail>, ApiError> {
    population.require(Permission::ResidentRead)?;
    let month = path_month(month)?;
    let today = today(&state).await?;
    Ok(Json(months::get(&state.db, month, today).await?))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_months))
        .routes(routes!(get_month))
}
