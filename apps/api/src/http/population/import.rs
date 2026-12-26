//! Import routes. The rules live in [`crate::population::import`]. A file is
//! read into memory, answered and forgotten.

use axum::{
    Json,
    extract::{
        DefaultBodyLimit, Multipart, State,
        multipart::{Field, MultipartError, MultipartRejection},
    },
    http::StatusCode,
};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use super::today;
use crate::{
    ApiError, AppState,
    access::Permission,
    error::Problem,
    population::{
        access::Population,
        import::{self, Choice, ImportReport},
    },
    writes::invalid,
};

/// Many times the list of a large Village.
const FILE_BYTES_MAX: usize = 10 * 1024 * 1024;
/// Room for the choices and the framing around the file.
const FORM_OVERHEAD: usize = 1024 * 1024;

/// The multipart form of an import.
#[derive(ToSchema)]
#[allow(dead_code)] // documents the form; the handler reads the parts itself
pub struct ImportForm {
    /// The list as Prodeskel exports it, at most 10 MB.
    #[schema(format = Binary, value_type = String)]
    file: Vec<u8>,
    /// What the unknown words of an earlier check mean: a JSON list of
    /// `ImportChoice`.
    choices: Option<String>,
}

struct Form {
    file: Vec<u8>,
    choices: Vec<Choice>,
}

fn multipart_error(error: &MultipartError) -> ApiError {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        ApiError::TooLarge("file_too_large")
    } else {
        ApiError::Validation(vec![invalid("file", "invalid_multipart")])
    }
}

/// The bytes of one part, at most as many as a file may have.
async fn bytes_of(mut field: Field<'_>) -> Result<Vec<u8>, ApiError> {
    let mut bytes = Vec::new();
    while let Some(chunk) = field.chunk().await.map_err(|e| multipart_error(&e))? {
        if bytes.len() + chunk.len() > FILE_BYTES_MAX {
            return Err(ApiError::TooLarge("file_too_large"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

async fn read_form(multipart: Result<Multipart, MultipartRejection>) -> Result<Form, ApiError> {
    let mut multipart =
        multipart.map_err(|_| ApiError::Validation(vec![invalid("file", "invalid_multipart")]))?;
    let mut form = Form {
        file: Vec::new(),
        choices: Vec::new(),
    };
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| multipart_error(&e))?
    {
        match field.name() {
            Some("file") => form.file = bytes_of(field).await?,
            Some("choices") => {
                form.choices = serde_json::from_slice(&bytes_of(field).await?)
                    .map_err(|_| ApiError::Validation(vec![invalid("choices", "invalid")]))?;
            }
            _ => {}
        }
    }
    if form.file.is_empty() {
        return Err(ApiError::Validation(vec![invalid("file", "required")]));
    }
    Ok(form)
}

/// Say what would happen to each Family of a file. It writes nothing, and the
/// file is not kept.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 409 `population_locked`; 413 `file_too_large`; 422
/// `validation_failed`; 503 `import_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/import/check",
    operation_id = "checkImport",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "What the file holds, with a line per problem", body = ImportReport),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is locked (code population_locked)", body = Problem, content_type = "application/problem+json"),
        (status = 413, description = "Over 10 MB (code file_too_large)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "A file that cannot be taken (code validation_failed; codes of field file: required, invalid_multipart, file_unreadable, file_too_complex, layout_unknown, columns_missing, number_stored_as_number, too_many_rows, several_sheets; of field choices: invalid)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another file is being read (code import_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn check_import(
    State(state): State<AppState>,
    population: Population,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Json<ImportReport>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let Form { file, choices } = read_form(multipart).await?;
    let today = today(&state).await?;
    import::check(
        &state.db,
        &state.sheets,
        population.mode,
        today,
        &file,
        choices,
    )
    .await
    .map(Json)
}

/// Record every Family of a file that is ready, in one step, and answer as the
/// check does. Families that are recorded already are left alone, so sending
/// the file again is safe. It leaves one Audit Entry, and the file is not kept.
///
/// # Errors
/// 403 `resident_data_disabled`, `resident_data_mode_mismatch` or
/// `permission_denied`; 409 `population_locked`; 413 `file_too_large`; 422
/// `validation_failed`; 503 `import_busy`.
#[utoipa::path(
    post,
    path = "/admin/population/import",
    operation_id = "takeImport",
    tag = "population",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body(content = ImportForm, content_type = "multipart/form-data"),
    responses(
        (status = 200, description = "What was taken over and what was not", body = ImportReport),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Population data is off here (code resident_data_disabled), the database holds the other kind of data (code resident_data_mode_mismatch), or the Role lacks resident.write (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Baseline is locked (code population_locked)", body = Problem, content_type = "application/problem+json"),
        (status = 413, description = "Over 10 MB (code file_too_large)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "A file that cannot be taken (code validation_failed; codes of field file: required, invalid_multipart, file_unreadable, file_too_complex, layout_unknown, columns_missing, number_stored_as_number, too_many_rows, several_sheets; of field choices: invalid)", body = Problem, content_type = "application/problem+json"),
        (status = 503, description = "Another file is being read (code import_busy)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn take_import(
    State(state): State<AppState>,
    population: Population,
    multipart: Result<Multipart, MultipartRejection>,
) -> Result<Json<ImportReport>, ApiError> {
    population.require(Permission::ResidentWrite)?;
    let Form { file, choices } = read_form(multipart).await?;
    let today = today(&state).await?;
    let (mode, actor) = (population.mode, population.user().id);
    import::take(&state.db, &state.sheets, mode, actor, today, &file, choices)
        .await
        .map(Json)
}

/// Both take a file, so only they accept a large body.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(check_import))
        .routes(routes!(take_import))
        .layer(DefaultBodyLimit::max(FILE_BYTES_MAX + FORM_OVERHEAD))
}
