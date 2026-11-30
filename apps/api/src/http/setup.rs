use axum::{Json, extract::Path, extract::State, http::StatusCode};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{json::ApiJson, purge::purge_now},
    village::{
        VillageProfile,
        setup::{self, SetupRequest, VillageCodeLookup},
    },
};

/// Preview the Village a Kepmendagri code names.
///
/// # Errors
/// 422 `village_code_format`; 404 `village_code_unknown`.
#[utoipa::path(
    get,
    path = "/admin/setup/village-codes/{code}",
    operation_id = "lookupVillageCode",
    tag = "setup",
    security(("session" = [])),
    params(("code" = String, Path, description = "Village code, dotted or plain")),
    responses(
        (status = 200, description = "The Village the code names", body = VillageCodeLookup),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The code is not in the region dataset (code village_code_unknown)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Not a village code (code validation_failed, field code, code village_code_format)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn lookup_village_code(
    user: CurrentUser,
    Path(code): Path<String>,
) -> Result<Json<VillageCodeLookup>, ApiError> {
    user.require(Permission::VillageManage)?;
    setup::lookup(&code).map(Json)
}

/// Create the Installation's Village, then purge the public cache.
///
/// # Errors
/// 422 `validation_failed` (`village_code_format`, `hamlet_term_length`); 404
/// `village_code_unknown`; 409 `setup_completed`.
#[utoipa::path(
    post,
    path = "/admin/setup",
    operation_id = "completeSetup",
    tag = "setup",
    security(("session" = [])),
    request_body = SetupRequest,
    responses(
        (status = 201, description = "The new Village", body = VillageProfile),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "The code is not in the region dataset (code village_code_unknown)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The Village already exists (code setup_completed)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid code (village_code_format) or hamlet term (hamlet_term_length), as field errors under validation_failed", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn complete_setup(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<SetupRequest>, ApiError>,
) -> Result<(StatusCode, Json<VillageProfile>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(request) = body?;
    let (profile, purge_job) = setup::complete(&state.db, user.id, &request).await?;
    purge_now(&state, purge_job).await;
    Ok((StatusCode::CREATED, Json(profile)))
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(lookup_village_code))
        .routes(routes!(complete_setup))
}
