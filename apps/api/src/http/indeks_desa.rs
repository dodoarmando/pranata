//! Indeks Desa Edition routes. Every admin route needs `village.manage`. The
//! rules live in [`crate::indeks_desa`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    error::Problem,
    http::{
        json::ApiJson,
        purge::{purge_now, settle},
    },
    ids::EditionId,
    indeks_desa::{self, Edition, EditionUpdate, NewEdition, PublicEdition},
};

/// A malformed id names no Edition.
fn edition_id(path: Result<Path<Uuid>, PathRejection>) -> Result<EditionId, ApiError> {
    path.map(|Path(id)| EditionId(id))
        .map_err(|_| ApiError::NotFound("edition_not_found"))
}

/// Every Indeks Desa Edition, newest year first.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/indeks-desa",
    operation_id = "listIndeksDesaEditions",
    tag = "indeks-desa",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every Edition, newest year first", body = Vec<Edition>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_indeks_desa_editions(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<Edition>>, ApiError> {
    user.require(Permission::VillageManage)?;
    indeks_desa::list(&state.db).await.map(Json)
}

/// Add an Edition, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `year`, code `year_invalid`; field `score_units`, code `score_invalid`; field `dimensions`, codes `dimension_invalid`, `duplicate`, `score_invalid`); 409 `edition_year_taken`.
#[utoipa::path(
    post,
    path = "/admin/indeks-desa",
    operation_id = "createIndeksDesaEdition",
    tag = "indeks-desa",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewEdition,
    responses(
        (status = 201, description = "The new Edition", body = Edition),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "An Edition for the year exists (code edition_year_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes year_invalid, score_invalid, dimension_invalid, duplicate)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_indeks_desa_edition(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewEdition>, ApiError>,
) -> Result<(StatusCode, Json<Edition>), ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let (edition, job) = indeks_desa::create(&state.db, user.id, input).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(edition)))
}

/// Replace an Edition's fields and dimension scores, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (as for creating); 404 `edition_not_found`; 409 `edition_year_taken` or `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/indeks-desa/{id}",
    operation_id = "updateIndeksDesaEdition",
    tag = "indeks-desa",
    params(
        ("id" = Uuid, Path, description = "Edition id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = EditionUpdate,
    responses(
        (status = 200, description = "The edited Edition", body = Edition),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Edition (code edition_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Another Edition has the year (code edition_year_taken), or updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes year_invalid, score_invalid, dimension_invalid, duplicate)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_indeks_desa_edition(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<EditionUpdate>, ApiError>,
) -> Result<Json<Edition>, ApiError> {
    user.require(Permission::VillageManage)?;
    let ApiJson(input) = body?;
    let id = edition_id(id)?;
    let outcome = indeks_desa::update(&state.db, user.id, id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete an Edition and its dimension scores, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `edition_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/indeks-desa/{id}",
    operation_id = "deleteIndeksDesaEdition",
    tag = "indeks-desa",
    params(
        ("id" = Uuid, Path, description = "Edition id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The Edition is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks village.manage (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Edition (code edition_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_indeks_desa_edition(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::VillageManage)?;
    let id = edition_id(id)?;
    let job = indeks_desa::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The Editions for the public site, newest year first, each with its change
/// from the previous year on the same scale.
///
/// # Errors
/// None expected.
#[utoipa::path(
    get,
    path = "/public/indeks-desa",
    operation_id = "getPublicIndeksDesa",
    tag = "public",
    responses(
        (status = 200, description = "The Editions, newest year first", body = Vec<PublicEdition>),
    )
)]
pub async fn get_public_indeks_desa(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicEdition>>, ApiError> {
    indeks_desa::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(
            list_indeks_desa_editions,
            create_indeks_desa_edition
        ))
        .routes(routes!(
            update_indeks_desa_edition,
            delete_indeks_desa_edition
        ))
        .routes(routes!(get_public_indeks_desa))
}
