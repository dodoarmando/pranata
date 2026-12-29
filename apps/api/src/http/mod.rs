pub mod albums;
pub mod announcements;
pub mod apbdes;
pub mod audit;
pub mod auth;
pub mod categories;
pub mod client_ip;
pub mod contacts;
pub mod content;
pub mod dashboard;
pub mod documents;
pub mod events;
pub mod figures;
pub mod government;
pub mod health;
pub mod indeks_desa;
pub mod institutions;
pub mod json;
pub mod map;
pub mod news;
pub mod pages;
pub mod partners;
pub mod passkeys;
pub mod population;
pub mod purge;
pub mod quick_links;
pub mod region;
pub mod request_id;
pub mod roles;
pub mod search;
pub mod security_headers;
pub mod session_cookie;
pub mod setup;
pub mod sitemap;
pub mod users;
pub mod village;
pub mod website;

use axum::{Router, middleware};
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;

use crate::{
    ApiError, AppState,
    auth::{csrf, session},
    openapi::ApiDoc,
};

/// Routes plus their `OpenAPI` metadata. Later tasks nest more routers here;
/// anything under `/api/admin` is CSRF-protected automatically (see
/// [`crate::auth::csrf`]) and takes [`crate::auth::CurrentUser`] to require a
/// signed-in User.
#[must_use]
///
/// The unauthenticated auth POSTs sit behind `limiter`, the per-IP limit
/// (see [`client_ip`]).
pub fn api_router(limiter: &client_ip::AuthLimiter) -> OpenApiRouter<AppState> {
    OpenApiRouter::with_openapi(ApiDoc::openapi()).nest(
        "/api",
        health::router()
            .merge(village::router())
            .merge(setup::router())
            .merge(audit::router())
            .merge(categories::router())
            .merge(partners::router())
            .merge(population::router())
            .merge(figures::router())
            .merge(quick_links::router())
            .merge(website::router())
            .merge(content::router())
            .merge(dashboard::router())
            .merge(contacts::router())
            .merge(documents::router())
            .merge(news::router())
            .merge(announcements::router())
            .merge(events::router())
            .merge(pages::router())
            .merge(albums::router())
            .merge(apbdes::router())
            .merge(users::router())
            .merge(roles::router())
            .merge(region::router())
            .merge(search::router())
            .merge(sitemap::router())
            .merge(government::router())
            .merge(indeks_desa::router())
            .merge(institutions::router())
            .merge(map::router())
            .merge(auth::router())
            .merge(passkeys::router())
            .merge(auth::unauthenticated_router().layer(client_ip::auth_limit_layer(limiter)))
            .merge(crate::media::router()),
    )
}

pub fn router(state: AppState, limiter: &client_ip::AuthLimiter) -> Router {
    let (router, _) = api_router(limiter).split_for_parts();
    let router = router
        .fallback(|| async { ApiError::NotFound("not_found") })
        .with_state(state.clone())
        // Inner to outer: the CSRF guard needs the session that `resolve` found.
        .layer(middleware::from_fn(csrf::guard))
        .layer(middleware::from_fn_with_state(state, session::resolve))
        .layer(middleware::map_response(security_headers::apply));
    request_id::layer(router)
}
