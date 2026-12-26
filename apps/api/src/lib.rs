//! Pranata API: the only component with database access (D-10).

pub mod access;
pub mod apbdes;
pub mod audit;
pub mod auth;
pub mod cache_purge;
pub mod categories;
pub mod config;
pub mod content;
pub mod dashboard;
pub mod db;
pub mod error;
pub mod government;
pub mod healthcheck;
pub mod http;
pub mod ids;
pub mod indeks_desa;
pub mod institutions;
pub mod jobs;
pub mod media;
pub mod openapi;
pub mod ordering;
pub mod partners;
pub mod population;
pub mod print;
pub mod quick_links;
pub mod region_codes;
pub mod rich_text;
pub mod search;
pub mod sitemap;
pub mod village;
pub mod website;
pub mod writes;

use std::sync::Arc;

use axum::Router;
use sqlx::PgPool;

pub use crate::auth::password::HashLimiter;
pub use crate::auth::session::SessionClock;
pub use crate::config::Config;
pub use crate::error::{ApiError, FieldError};

/// Shared handler state.
#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    /// Clock for session expiry; tests inject a fixed one.
    pub clock: Arc<dyn SessionClock>,
    /// Limits concurrent password hashing (memory-hard, so it must be bounded).
    pub hasher: HashLimiter,
    /// Where uploaded files are kept.
    pub storage: Arc<dyn media::Storage>,
    /// Signals the web server to drop its cached public pages.
    pub purger: cache_purge::Purger,
    /// The WebAuthn Relying Party for Passkeys, from the public origin.
    pub webauthn: Arc<webauthn_rs::Webauthn>,
    /// Renders prints, one at a time (D-87).
    pub printer: print::Printer,
    /// Reads the spreadsheets of the import, one at a time (D-79).
    pub sheets: population::import::SheetReader,
}

/// Build the full router, mounted under `/api`, with its own per-IP limiter.
pub fn app(state: AppState) -> Router {
    app_with_limiter(state, &http::client_ip::auth_limiter())
}

/// Like [`app`], with a limiter the caller keeps: the server prunes its
/// stale entries in the background.
pub fn app_with_limiter(state: AppState, limiter: &http::client_ip::AuthLimiter) -> Router {
    http::router(state, limiter)
}
