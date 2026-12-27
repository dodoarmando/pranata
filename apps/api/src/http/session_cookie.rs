//! What every HTTP sign-in answers with: the session cookie, and who is
//! signed in. Password sign-in ([`super::auth`]) and Passkey sign-in
//! ([`super::passkeys`]) both end here.

use axum::{
    Json,
    http::{HeaderMap, HeaderValue, header},
    response::{AppendHeaders, IntoResponse},
};
use serde::Serialize;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{
    ApiError, access,
    audit::{self, AuditAction, NewAuditEntry},
    auth::{self, CurrentUser, Identified, session, sudo::SUDO_WINDOW},
    config::ResidentData,
    population::state,
    village,
};

/// The signed-in User and the CSRF token to send as `x-csrf-token`.
#[derive(Serialize, ToSchema)]
pub struct SessionInfo {
    pub user: CurrentUser,
    pub csrf_token: String,
    /// When Sudo Mode closes (RFC 3339); null when the window is closed or was
    /// never opened.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub sudo_until: Option<OffsetDateTime>,
    /// True while no Village exists yet, so the web app sends the first
    /// Administrator to the Setup Wizard.
    pub setup_required: bool,
    /// Whose residents this Installation holds; "off" hides everything about
    /// population data.
    pub resident_data: ResidentData,
    /// Whether the Baseline is locked, which changes what the menu offers;
    /// false while population data is off.
    pub population_locked: bool,
}

impl std::fmt::Debug for SessionInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionInfo")
            .field("user", &self.user)
            .field("csrf_token", &"[redacted]")
            .field("sudo_until", &self.sudo_until)
            .field("setup_required", &self.setup_required)
            .field("resident_data", &self.resident_data)
            .field("population_locked", &self.population_locked)
            .finish()
    }
}

/// [`SessionInfo::population_locked`].
pub(crate) async fn population_locked(
    conn: &mut PgConnection,
    switch: ResidentData,
) -> Result<bool, ApiError> {
    Ok(switch != ResidentData::Off && state::is_locked(conn).await?)
}

pub(crate) fn no_store() -> AppendHeaders<[(header::HeaderName, HeaderValue); 1]> {
    AppendHeaders([(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))])
}

/// A session just opened by a sign-in, ready to answer with.
pub struct SignedIn {
    token: String,
    remember: bool,
    body: SessionInfo,
}

impl IntoResponse for SignedIn {
    fn into_response(self) -> axum::response::Response {
        (
            AppendHeaders([(
                header::SET_COOKIE,
                session::cookie_value(&self.token, self.remember),
            )]),
            no_store(),
            Json(self.body),
        )
            .into_response()
    }
}

/// What every sign-in does once the credential checked out, in the caller's
/// transaction: replace the session this browser already holds with a new
/// one (in Sudo Mode) and record `summary` as a sign-in.
pub(crate) async fn begin_session(
    conn: &mut PgConnection,
    headers: &HeaderMap,
    user: Identified,
    remember: bool,
    now: OffsetDateTime,
    resident_data: ResidentData,
    summary: String,
) -> Result<SignedIn, ApiError> {
    if let Some(old) = session::token_from_headers(headers) {
        session::delete(conn, &auth::hash_token(&old)).await?;
    }
    let grants = access::load_for_user(conn, user.id).await?;
    // Also the cookie's `Max-Age`: closing the browser must sign them out.
    let remember = remember && !session::is_short_lived(resident_data, &grants.permissions);
    let new = session::create(conn, user.id, remember, now).await?;
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(user.id),
            action: AuditAction::SignIn,
            object_type: "user",
            object_id: user.id.0.to_string(),
            summary,
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let body = SessionInfo {
        user: CurrentUser {
            id: user.id,
            username: user.username,
            display_name: user.display_name,
            role: grants.role,
            permissions: grants.permissions,
        },
        csrf_token: new.csrf_token,
        sudo_until: Some(now + SUDO_WINDOW),
        setup_required: village::setup_required(conn).await?,
        resident_data,
        population_locked: population_locked(conn, resident_data).await?,
    };
    Ok(SignedIn {
        token: new.token,
        remember,
        body,
    })
}
