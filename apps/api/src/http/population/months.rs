//! The months of the Monthly Recap; see [`crate::population::months`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{now, today};
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::{json::ApiJson, purge::purge_now},
    population::{
        access::Population,
        books::SignedPaper,
        months::{self, MonthDetail, MonthLine, SendInput},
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

/// Close a month that is over, so that it can be signed: its figures and both
/// books are stored and follow the facts no longer. Its prints are the stored ones
/// from then on, on the paper and with the signers named here.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `month_not_found`; 409 `population_not_locked`,
/// `month_not_ended`, `earlier_month_not_sent`, `recap_does_not_add_up`,
/// `month_sent` or `month_changed`; 422 `signer_inactive`; 503 `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/months/{month}/close",
    operation_id = "closeMonth",
    tag = "population",
    params(
        ("month" = String, Path, description = "The month as YYYY-MM", example = "2027-01"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = SignedPaper,
    responses(
        (status = 204, description = "The month is closed"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not a month that the recap has (code month_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), the month is not over (code month_not_ended), one before it is not Sent (code earlier_month_not_sent), the recap does not agree with the residents (code recap_does_not_add_up, see difference in getMonth), the month is Sent already (code month_sent), or it was closed or something it counts changed meanwhile (code month_changed; read it again)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Who should sign has no active Tenure (code signer_inactive)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print is being made (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn close_month(
    State(state): State<AppState>,
    population: Population,
    month: Result<Path<String>, PathRejection>,
    body: Result<ApiJson<SignedPaper>, ApiError>,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let ApiJson(paper) = body?;
    let month = path_month(month)?;
    let (actor, mode) = (population.user().id, population.mode);
    let clock = now(&state).await?;
    let printer = &state.printer;
    months::close(&state.db, printer, mode, actor, month, &paper, clock).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Reopen a closed month in which a mistake turned up. It is as if it had never
/// been closed: its stored figures and prints are gone.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `month_not_found`; 409 `population_not_locked`,
/// `month_not_closed` or `month_sent`.
#[utoipa::path(
    post,
    path = "/admin/population/months/{month}/reopen",
    operation_id = "reopenMonth",
    tag = "population",
    params(
        ("month" = String, Path, description = "The month as YYYY-MM", example = "2027-01"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The month is open again"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not a month that the recap has (code month_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), the month is open (code month_not_closed), or it is Sent and final (code month_sent)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reopen_month(
    State(state): State<AppState>,
    population: Population,
    month: Result<Path<String>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let month = path_month(month)?;
    let (actor, mode) = (population.user().id, population.mode);
    months::reopen(&state.db, mode, actor, month, today(&state).await?).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Mark a closed month as Sent to the district. Nothing reopens it after that, and
/// the next month can be closed once it is over. The public figures become those
/// of this month, so the public cache is purged. Needs Sudo Mode.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 404 `month_not_found`; 409
/// `population_not_locked`, `month_not_closed`, `month_sent` or `month_changed`;
/// 422 `sent_date_invalid` or `validation_failed`.
#[utoipa::path(
    post,
    path = "/admin/population/months/{month}/send",
    operation_id = "sendMonth",
    tag = "population",
    params(
        ("month" = String, Path, description = "The month as YYYY-MM", example = "2027-01"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = SendInput,
    responses(
        (status = 204, description = "The month is Sent"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.write (code permission_denied), or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not a month that the recap has (code month_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is not locked (code population_not_locked), the month is open (code month_not_closed), it is Sent already (code month_sent), or it was reopened and closed again since closed_at (code month_changed; read it again)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The day is not after the month, or after today (code sent_date_invalid), or invalid fields (code validation_failed; field note, codes text_too_long, number_in_text)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn send_month(
    State(state): State<AppState>,
    population: Population,
    month: Result<Path<String>, PathRejection>,
    body: Result<ApiJson<SendInput>, ApiError>,
) -> Result<StatusCode, ApiError> {
    population.require(Permission::ResidentWrite)?;
    population.session.require_sudo(state.clock.now())?;
    let ApiJson(input) = body?;
    let month = path_month(month)?;
    let (actor, mode) = (population.user().id, population.mode);
    let job = months::send(&state.db, mode, actor, month, input, now(&state).await?).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_months))
        .routes(routes!(get_month))
        .routes(routes!(close_month))
        .routes(routes!(reopen_month))
        .routes(routes!(send_month))
}
