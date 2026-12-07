//! The public search route.

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    content::{self, ContentKind},
    error::Problem,
    search::{self, SearchPage},
    writes::{self, invalid},
};

/// What to look for. Empty `kind` and `page` count as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchQuery {
    /// The words to find, 2 to 100 characters after trimming.
    #[param(value_type = Option<String>, min_length = 2, max_length = 100)]
    q: Option<String>,
    /// Only this kind: `news_post`, `page`, `announcement`, `event` or
    /// `transparency_document`.
    #[param(value_type = Option<String>)]
    kind: Option<String>,
    /// From 1; 10 hits per page.
    #[param(value_type = Option<i64>, minimum = 1)]
    page: Option<String>,
}

/// Search the Published content: News Posts, Pages, Announcements in effect,
/// Events and Transparency Documents. Typos in titles still match.
///
/// # Errors
/// 404 `village_not_initialized` (checked first); 422 `validation_failed` (field `q`, code `query_length`; field `kind`, code `invalid`; field `page`, code `invalid`).
#[utoipa::path(
    get,
    path = "/public/search",
    operation_id = "searchPublic",
    tag = "public",
    params(SearchQuery),
    responses(
        (status = 200, description = "A page of hits, best first, and their total", body = SearchPage),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid query (code validation_failed; field codes query_length, invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn search_public(
    State(state): State<AppState>,
    query: Result<Query<SearchQuery>, QueryRejection>,
) -> Result<Json<SearchPage>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let mut errors = Vec::new();
    let q = search::validated_query(query.q.as_deref()).unwrap_or_else(|error| {
        errors.push(error);
        String::new()
    });
    let kind = query
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .and_then(|text| {
            let kind = ContentKind::parse(text).filter(|kind| search::KINDS.contains(kind));
            if kind.is_none() {
                errors.push(invalid("kind", "invalid"));
            }
            kind
        });
    let page = content::page_number(query.page.as_deref()).unwrap_or_else(|_| {
        errors.push(invalid("page", "invalid"));
        1
    });
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    search::public(&state.db, &q, kind, page, state.clock.now())
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(search_public))
}
