//! Transparency Document routes: the editor's create, read and update, and
//! the public list. Moving a document between statuses and deleting it are
//! the shared routes of [`super::content`]; they also copy and withdraw its
//! public PDF.

use axum::{
    Json,
    extract::{Path, Query, State, rejection::PathRejection, rejection::QueryRejection},
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    auth::CurrentUser,
    content::{
        self,
        documents::{
            self, DocumentType, NewTransparencyDocument, PublicDocumentPage, TransparencyDocument,
            TransparencyDocumentUpdate,
        },
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, content_id},
        json::ApiJson,
        purge::settle,
    },
    writes::{self, invalid},
};

/// Save a new Transparency Document as a Draft by the signed-in User.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `document_type`, code `invalid`; field `fiscal_year`, code `year_invalid`; field `description`, code `text_too_long`; field `file_asset_id`, code `file_not_pdf`).
#[utoipa::path(
    post,
    path = "/admin/transparency-documents",
    operation_id = "createTransparencyDocument",
    tag = "documents",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewTransparencyDocument,
    responses(
        (status = 201, description = "The new Draft", body = TransparencyDocument),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, invalid, year_invalid, text_too_long, file_not_pdf)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_transparency_document(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewTransparencyDocument>, ApiError>,
) -> Result<(StatusCode, Json<TransparencyDocument>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let created = documents::create(&state.db, &Actor::from(&user), input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// A Transparency Document for its editor.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/transparency-documents/{id}",
    operation_id = "getTransparencyDocument",
    tag = "documents",
    params(("id" = Uuid, Path, description = "Transparency Document id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Transparency Document", body = TransparencyDocument),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Transparency Document (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_transparency_document(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<TransparencyDocument>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    documents::get(&state.db, &Actor::from(&user), id)
        .await
        .map(Json)
}

/// Replace every field of a Transparency Document. A Published one purges the
/// public cache; replacing its file moves the public PDF.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating, and `required` for a missing `description`); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/transparency-documents/{id}",
    operation_id = "putTransparencyDocument",
    tag = "documents",
    params(
        ("id" = Uuid, Path, description = "Transparency Document id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = TransparencyDocumentUpdate,
    responses(
        (status = 200, description = "The saved Transparency Document", body = TransparencyDocument),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Transparency Document (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating, and required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_transparency_document(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<TransparencyDocumentUpdate>, ApiError>,
) -> Result<Json<TransparencyDocument>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = documents::update(&state, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The filters of the public list. Empty text counts as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicDocumentQuery {
    /// Only this type, or several separated by commas.
    #[param(value_type = Option<DocumentType>)]
    r#type: Option<String>,
    /// Only this fiscal year, 2000 to 2100.
    #[param(value_type = Option<i64>, minimum = 2000, maximum = 2100)]
    year: Option<String>,
    /// From 1; 20 documents per page.
    #[param(value_type = Option<i64>, minimum = 1)]
    page: Option<String>,
}

fn present(value: Option<&String>) -> Option<&str> {
    value
        .map(|text| text.trim())
        .filter(|text| !text.is_empty())
}

/// The Published Transparency Documents, newest fiscal year first, then the
/// newest publication first.
///
/// # Errors
/// 404 `village_not_initialized` (checked first); 422 `validation_failed` (field `type`, code `invalid`; field `year`, code `year_invalid`; field `page`, code `invalid`).
#[utoipa::path(
    get,
    path = "/public/documents",
    operation_id = "listPublicDocuments",
    tag = "public",
    params(PublicDocumentQuery),
    responses(
        (status = 200, description = "A page of Published documents, their total and the fiscal years of the type", body = PublicDocumentPage),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter (code validation_failed; field codes invalid, year_invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_public_documents(
    State(state): State<AppState>,
    query: Result<Query<PublicDocumentQuery>, QueryRejection>,
) -> Result<Json<PublicDocumentPage>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let mut errors = Vec::new();
    let types = present(query.r#type.as_ref()).and_then(|text| {
        let types: Option<Vec<DocumentType>> = text
            .split(',')
            .map(|part| DocumentType::parse(part.trim()))
            .collect();
        if types.is_none() {
            errors.push(invalid("type", "invalid"));
        }
        types
    });
    let year = present(query.year.as_ref()).and_then(|text| {
        documents::parse_year("year", text)
            .map_err(|error| errors.push(error))
            .ok()
    });
    let page = content::page_number(query.page.as_deref()).unwrap_or_else(|_| {
        errors.push(invalid("page", "invalid"));
        1
    });
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    documents::public_list(&state.db, types.as_deref(), year, page)
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_transparency_document))
        .routes(routes!(
            get_transparency_document,
            put_transparency_document
        ))
        .routes(routes!(list_public_documents))
}
