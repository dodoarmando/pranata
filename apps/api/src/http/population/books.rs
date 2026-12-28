//! The books of the village administration and who signs them; see
//! [`crate::population::books`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    response::Response,
};
use utoipa_axum::{router::OpenApiRouter, routes};

use super::{months::path_month, today};
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    http::json::ApiJson,
    population::{
        access::Population,
        books::{
            self, Book, MonthBook, SignedPaper, Signers,
            register::{RegisterInput, print_register},
        },
    },
    print::pdf_response,
};

/// Everyone who can sign a book, with the village head and the village secretary
/// apart: they sign unless someone else is chosen.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/population/signers",
    operation_id = "getSigners",
    tag = "population",
    security(("session" = [])),
    responses(
        (status = 200, description = "The signers", body = Signers),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_signers(
    State(state): State<AppState>,
    population: Population,
) -> Result<Json<Signers>, ApiError> {
    population.require(Permission::ResidentRead)?;
    Ok(Json(books::signers(&state.db).await?))
}

/// The Monthly Recap as a PDF, book B.3. While the month is open every page says
/// that it is a draft. A closed or Sent month always gives the PDF that was stored
/// when it was closed, whatever paper and signers the request names.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `month_not_found`; 422 `signer_inactive`; 503
/// `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/months/{month}/recap/print",
    operation_id = "printRecap",
    tag = "population",
    params(
        ("month" = String, Path, description = "The month as YYYY-MM", example = "2027-01"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = SignedPaper,
    responses(
        (status = 200, description = "The PDF", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not a month that the recap has (code month_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Who should sign has no active Tenure (code signer_inactive); only while the month is open", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print is being made (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_recap(
    State(state): State<AppState>,
    population: Population,
    month: Result<Path<String>, PathRejection>,
    body: Result<ApiJson<SignedPaper>, ApiError>,
) -> Result<Response, ApiError> {
    print(&state, &population, Book::Recap, month, body).await
}

/// The Mutation Register of a month as a PDF, book B.2: everyone who came into
/// the Village or went out of it. While the month is open every page says that it
/// is a draft. A closed or Sent month always gives the PDF that was stored when it
/// was closed, whatever paper and signers the request names. The print is recorded
/// with everyone on it.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 404 `month_not_found`; 422 `signer_inactive`; 503
/// `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/months/{month}/mutations/print",
    operation_id = "printMutations",
    tag = "population",
    params(
        ("month" = String, Path, description = "The month as YYYY-MM", example = "2027-01"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = SignedPaper,
    responses(
        (status = 200, description = "The PDF", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.read (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "Not a month that the recap has (code month_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Who should sign has no active Tenure (code signer_inactive); only while the month is open", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print is being made (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_mutations(
    State(state): State<AppState>,
    population: Population,
    month: Result<Path<String>, PathRejection>,
    body: Result<ApiJson<SignedPaper>, ApiError>,
) -> Result<Response, ApiError> {
    print(&state, &population, Book::Mutations, month, body).await
}

/// The Resident Register as a PDF, book B.1: who lives in the Village, a Hamlet
/// or an RT on the day of printing, with every NIK and family card number. It is
/// laid out anew each time, before the lock too. Needs Sudo Mode, and the print
/// is recorded with everyone on it.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch`,
/// `permission_denied` or `sudo_required`; 404 `region_unit_not_found`; 422
/// `signer_inactive`; 503 `print_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/register/print",
    operation_id = "printResidentRegister",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = RegisterInput,
    responses(
        (status = 200, description = "The PDF", content_type = "application/pdf", body = Vec<u8>),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), the Role lacks resident.sensitive (code permission_denied), or Sudo Mode is closed (code sudo_required)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Hamlet or RT (code region_unit_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Who should sign has no active Tenure (code signer_inactive)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another print is being made (code print_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn print_resident_register(
    State(state): State<AppState>,
    population: Population,
    body: Result<ApiJson<RegisterInput>, ApiError>,
) -> Result<Response, ApiError> {
    population.require(Permission::ResidentSensitive)?;
    population.session.require_sudo(state.clock.now())?;
    let ApiJson(input) = body?;
    let pdf = print_register(
        &state.db,
        &state.printer,
        population.mode,
        population.user().id,
        today(&state).await?,
        &input,
    )
    .await?;
    Ok(pdf_response(pdf.bytes, &pdf.file_name))
}

async fn print(
    state: &AppState,
    population: &Population,
    book: Book,
    month: Result<Path<String>, PathRejection>,
    body: Result<ApiJson<SignedPaper>, ApiError>,
) -> Result<Response, ApiError> {
    population.require(Permission::ResidentRead)?;
    let ApiJson(paper) = body?;
    let month = path_month(month)?;
    let today = today(state).await?;
    let pdf = books::print_month(
        &state.db,
        &state.printer,
        population.mode,
        population.user().id,
        today,
        MonthBook { book, month },
        &paper,
    )
    .await?;
    Ok(pdf_response(pdf.bytes, &pdf.file_name))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_signers))
        .routes(routes!(print_recap))
        .routes(routes!(print_mutations))
        .routes(routes!(print_resident_register))
}
