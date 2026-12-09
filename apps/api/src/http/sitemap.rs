//! The public sitemap route.

use axum::{Json, extract::State};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    error::Problem,
    sitemap::{self, PublicSitemap},
    writes,
};

/// The Published items that have a detail page: News Posts, Pages, Albums,
/// Events and Announcements in effect, by kind and then last change, newest
/// first, at most 5000.
///
/// # Errors
/// 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/sitemap",
    operation_id = "getPublicSitemap",
    tag = "public",
    responses(
        (status = 200, description = "The sitemap entries", body = PublicSitemap),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_sitemap(
    State(state): State<AppState>,
) -> Result<Json<PublicSitemap>, ApiError> {
    writes::ensure_village(&state.db).await?;
    sitemap::public(&state.db, state.clock.now())
        .await
        .map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_public_sitemap))
}
