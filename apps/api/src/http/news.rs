//! News Post routes: the editor's create, read and update, and the public
//! list and detail. Moving a post between statuses, deleting it and changing
//! its address are the shared routes of [`super::content`].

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
        news::{self, NewNewsPost, NewsPost, NewsPostUpdate, PublicNewsLookup, PublicNewsPage},
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, content_id},
        json::ApiJson,
        purge::settle,
    },
    ids::CategoryId,
    writes::{self, invalid},
};

/// Save a new News Post as a Draft by the signed-in User.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `body`, codes `body_invalid`, `body_too_large`; field `category_id`, code `category_not_found`; field `cover_asset_id`, code `photo_not_image`; field `cover_caption`, code `text_too_long`).
#[utoipa::path(
    post,
    path = "/admin/news-posts",
    operation_id = "createNewsPost",
    tag = "news",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewNewsPost,
    responses(
        (status = 201, description = "The new Draft", body = NewsPost),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, body_invalid, body_too_large, category_not_found, photo_not_image, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_news_post(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewNewsPost>, ApiError>,
) -> Result<(StatusCode, Json<NewsPost>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let created = news::create(&state.db, &Actor::from(&user), input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// A News Post for its editor.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/news-posts/{id}",
    operation_id = "getNewsPost",
    tag = "news",
    params(("id" = Uuid, Path, description = "News Post id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The News Post", body = NewsPost),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such News Post (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_news_post(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<NewsPost>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    news::get(&state.db, &Actor::from(&user), id)
        .await
        .map(Json)
}

/// Replace every field of a News Post. A Published post purges the public
/// cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/news-posts/{id}",
    operation_id = "putNewsPost",
    tag = "news",
    params(
        ("id" = Uuid, Path, description = "News Post id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = NewsPostUpdate,
    responses(
        (status = 200, description = "The saved News Post", body = NewsPost),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such News Post (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating, and body_required for a Published post without body text), or the cover is not a ready image (code cover_not_ready, Published post)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_news_post(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<NewsPostUpdate>, ApiError>,
) -> Result<Json<NewsPost>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = news::update(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// The filters of the public list. Empty text counts as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicNewsQuery {
    /// Only this Category.
    category: Option<String>,
    /// From 1; 9 posts per page.
    page: Option<String>,
}

/// Published News Posts, newest first publication first.
///
/// # Errors
/// 404 `village_not_initialized` (checked first); 422 `validation_failed` (fields `category`, `page`, code `invalid`).
#[utoipa::path(
    get,
    path = "/public/news",
    operation_id = "listPublicNews",
    tag = "public",
    params(PublicNewsQuery),
    responses(
        (status = 200, description = "A page of published News Posts and their total", body = PublicNewsPage),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid filter (code validation_failed; field code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_public_news(
    State(state): State<AppState>,
    query: Result<Query<PublicNewsQuery>, QueryRejection>,
) -> Result<Json<PublicNewsPage>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let category = query
        .category
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(|text| {
            Uuid::parse_str(text)
                .map(CategoryId)
                .map_err(|_| ApiError::Validation(vec![invalid("category", "invalid")]))
        })
        .transpose()?;
    let page = content::page_number(query.page.as_deref())?;
    news::public_list(&state.db, category, page).await.map(Json)
}

/// The published News Post at an address, or the current address of an old
/// one (`moved`; the public site answers it with a 301, D-25).
///
/// # Errors
/// 404 `not_found` or `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/news/{slug}",
    operation_id = "getPublicNews",
    tag = "public",
    params(("slug" = String, Path, description = "The News Post's Slug")),
    responses(
        (status = 200, description = "The News Post (result found), or its current Slug (result moved)", body = PublicNewsLookup),
        (status = 404, description = "No published News Post has or had this Slug (code not_found), or the Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_news(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<PublicNewsLookup>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let own_host = state.config.public_origin.host_str().unwrap_or_default();
    news::public_detail(&state.db, &slug, own_host)
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_news_post))
        .routes(routes!(get_news_post, put_news_post))
        .routes(routes!(list_public_news))
        .routes(routes!(get_public_news))
}
