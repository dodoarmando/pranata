use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{AppendHeaders, IntoResponse},
};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState, access,
    audit::{self, AuditAction, NewAuditEntry},
    auth::{
        self, CurrentUser, Identified, access_link, password,
        session::{self, AuthSession},
        sudo::{self, SUDO_WINDOW},
        throttle::{self, FailureKind},
    },
    error::Problem,
    http::{json::ApiJson, passkeys},
    ids::UserId,
    village,
};

/// What sign-in verifies for `password`. A password longer than
/// [`password::MAX_LENGTH`] cannot be valid, so a fixed placeholder takes its
/// place: the run still costs one argon2 verification, but never on attacker-sized input.
fn verification_input(password: &str) -> &str {
    if password.chars().count() > password::MAX_LENGTH {
        ""
    } else {
        password
    }
}

#[derive(Deserialize, ToSchema)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    /// Keep the session for 30 days instead of until the browser closes.
    #[serde(default)]
    pub remember: bool,
}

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
}

#[derive(Deserialize, ToSchema)]
pub struct SudoRequest {
    pub password: String,
}

impl std::fmt::Debug for SudoRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SudoRequest")
            .field("password", &"[redacted]")
            .finish()
    }
}

/// The Access Link token travels in the body, never in the URL, so request
/// logs and proxies cannot capture it.
#[derive(Deserialize, ToSchema)]
pub struct RedeemAccessLinkRequest {
    pub token: String,
    pub password: String,
}

impl std::fmt::Debug for LoginRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginRequest")
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .field("remember", &self.remember)
            .finish()
    }
}

impl std::fmt::Debug for RedeemAccessLinkRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedeemAccessLinkRequest")
            .field("token", &"[redacted]")
            .field("password", &"[redacted]")
            .finish()
    }
}

impl std::fmt::Debug for SessionInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionInfo")
            .field("user", &self.user)
            .field("csrf_token", &"[redacted]")
            .field("sudo_until", &self.sudo_until)
            .field("setup_required", &self.setup_required)
            .finish()
    }
}

pub(crate) fn no_store() -> AppendHeaders<[(header::HeaderName, HeaderValue); 1]> {
    AppendHeaders([(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))])
}

struct Account {
    id: UserId,
    username: String,
    display_name: String,
    password_hash: Option<String>,
    is_active: bool,
}

/// Sign in with a username and password.
///
/// # Errors
/// 401 `invalid_credentials`, identical for an unknown user and a wrong
/// password; 429 `too_many_attempts` after ten failures in 15 minutes.
#[utoipa::path(
    post,
    path = "/auth/login",
    operation_id = "login",
    tag = "auth",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Signed in; the session cookie is set", body = SessionInfo),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Wrong username or password (code invalid_credentials)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many failed attempts for this account (code too_many_attempts) or too many requests from this address (code too_many_requests); Retry-After gives the seconds to wait", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    ApiJson(request): ApiJson<LoginRequest>,
) -> Result<SignedIn, ApiError> {
    let invalid = ApiError::Unauthorized("invalid_credentials");
    let username = request.username.trim().to_lowercase();
    // Before argon2: a locked account costs nothing to refuse.
    throttle::check(&state.db, &username, FailureKind::SignIn, state.clock.now()).await?;
    let account = sqlx::query_as!(
        Account,
        r#"SELECT id AS "id: UserId", username, display_name, password_hash, is_active
           FROM users WHERE username = $1"#,
        username,
    )
    .fetch_optional(&state.db)
    .await?;

    // Every failure path costs one argon2 run (the dummy hash stands in for
    // a missing or unusable one, a fixed placeholder for an overlong password), so timing does not tell an unknown user
    // from a wrong password. Runs are bounded by the hash limiter.
    let hash = account
        .as_ref()
        .filter(|account| account.is_active)
        .and_then(|account| account.password_hash.clone());
    let verified = state
        .hasher
        .verify(verification_input(&request.password).to_owned(), hash)
        .await?;
    let Some(account) = account.filter(|_| verified) else {
        throttle::record_failure(&state.db, &username, FailureKind::SignIn, state.clock.now())
            .await?;
        return Err(invalid);
    };

    let now = state.clock.now();
    let mut tx = state.db.begin().await?;
    throttle::clear(&mut tx, &account.username, FailureKind::SignIn).await?;
    let summary = format!("{} signed in", account.username);
    let user = Identified {
        id: account.id,
        username: account.username,
        display_name: account.display_name,
    };
    let signed_in = begin_session(&mut tx, &headers, user, request.remember, now, summary).await?;
    tx.commit().await?;
    Ok(signed_in)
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
    summary: String,
) -> Result<SignedIn, ApiError> {
    if let Some(old) = session::token_from_headers(headers) {
        session::delete(conn, &auth::hash_token(&old)).await?;
    }
    let new = session::create(conn, user.id, remember, now).await?;
    let (role, permissions) = access::load_for_user(conn, user.id).await?;
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(user.id),
            action: AuditAction::SignIn,
            object_type: "user",
            object_id: user.id.0.to_string(),
            summary,
            changes: Vec::new(),
        },
    )
    .await?;
    let body = SessionInfo {
        user: CurrentUser {
            id: user.id,
            username: user.username,
            display_name: user.display_name,
            role,
            permissions,
        },
        csrf_token: new.csrf_token,
        sudo_until: Some(now + SUDO_WINDOW),
        setup_required: village::setup_required(conn).await?,
    };
    Ok(SignedIn {
        token: new.token,
        remember,
        body,
    })
}

/// End the current session.
///
/// # Errors
/// 401 `unauthenticated`; 403 `csrf_mismatch` without the CSRF header.
#[utoipa::path(
    post,
    path = "/auth/logout",
    operation_id = "logout",
    tag = "auth",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    responses(
        (status = 204, description = "Signed out; the session cookie is cleared"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Missing or wrong CSRF token (code csrf_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    session: AuthSession,
) -> Result<impl IntoResponse, ApiError> {
    let mut tx = state.db.begin().await?;
    session::delete(&mut tx, &session.token_hash).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(session.user.id),
            action: AuditAction::SignOut,
            object_type: "user",
            object_id: session.user.id.0.to_string(),
            summary: format!("{} signed out", session.user.username),
            changes: Vec::new(),
        },
    )
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::NO_CONTENT,
        AppendHeaders([(header::SET_COOKIE, session::clear_cookie_value())]),
    ))
}

/// The signed-in User and their CSRF token.
///
/// # Errors
/// 401 `unauthenticated`.
#[utoipa::path(
    get,
    path = "/auth/me",
    operation_id = "getMe",
    tag = "auth",
    security(("session" = [])),
    responses(
        (status = 200, description = "The current session", body = SessionInfo),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_me(
    State(state): State<AppState>,
    session: AuthSession,
) -> Result<impl IntoResponse, ApiError> {
    let sudo_until = session.sudo_until(state.clock.now());
    let setup_required = village::setup_required(&mut *state.db.acquire().await?).await?;
    Ok((
        no_store(),
        Json(SessionInfo {
            user: session.user,
            csrf_token: session.csrf_token,
            sudo_until,
            setup_required,
        }),
    ))
}

/// Confirm the password to open Sudo Mode for this session.
///
/// # Errors
/// 401 `invalid_credentials` for a wrong password; 403 `csrf_mismatch`
/// without the CSRF header; 429 `too_many_attempts` for a locked account.
#[utoipa::path(
    post,
    path = "/auth/sudo",
    operation_id = "confirmSudo",
    tag = "auth",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = SudoRequest,
    responses(
        (status = 204, description = "Password confirmed; Sudo Mode is open for 10 minutes"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 401, description = "Not signed in (code unauthenticated) or wrong password (code invalid_credentials)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "Missing or wrong CSRF token (code csrf_mismatch)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many failed attempts for this account (code too_many_attempts); Retry-After gives the seconds to wait", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn confirm_sudo(
    State(state): State<AppState>,
    session: AuthSession,
    ApiJson(request): ApiJson<SudoRequest>,
) -> Result<StatusCode, ApiError> {
    // Sudo checks the same password but counts its failures apart from sign-in
    // ones, so a locked sign-in does not lock a signed-in User out of Sudo.
    throttle::check(
        &state.db,
        &session.user.username,
        FailureKind::Sudo,
        state.clock.now(),
    )
    .await?;
    let hash = sqlx::query_scalar!(
        "SELECT password_hash FROM users WHERE id = $1",
        session.user.id.0,
    )
    .fetch_one(&state.db)
    .await?;
    let verified = state
        .hasher
        .verify(verification_input(&request.password).to_owned(), hash)
        .await?;
    if !verified {
        throttle::record_failure(
            &state.db,
            &session.user.username,
            FailureKind::Sudo,
            state.clock.now(),
        )
        .await?;
        return Err(ApiError::Unauthorized("invalid_credentials"));
    }

    let mut tx = state.db.begin().await?;
    throttle::clear(&mut tx, &session.user.username, FailureKind::Sudo).await?;
    sudo::reopen(
        &mut tx,
        &session,
        state.clock.now(),
        format!("{} confirmed their password", session.user.username),
    )
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Set a password with an Access Link. The link works once.
///
/// # Errors
/// 404 `access_link_not_found`, 410 `access_link_used`,
/// `access_link_revoked` or `access_link_expired`, 422 `password_length`.
#[utoipa::path(
    post,
    path = "/auth/access-links/redeem",
    operation_id = "setPasswordWithAccessLink",
    tag = "auth",
    request_body = RedeemAccessLinkRequest,
    responses(
        (status = 204, description = "Password set; the link is used up"),
        (status = 404, description = "Unknown link (code access_link_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 410, description = "Link used or expired (codes access_link_used, access_link_revoked, access_link_expired)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Password length rule broken (code password_length)", body = Problem, content_type = "application/problem+json"),
        (status = 429, description = "Too many requests from this address (code too_many_requests); Retry-After gives the seconds to wait", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn set_password_with_access_link(
    State(state): State<AppState>,
    ApiJson(request): ApiJson<RedeemAccessLinkRequest>,
) -> Result<StatusCode, ApiError> {
    access_link::redeem(
        &state.db,
        &state.hasher,
        &request.token,
        &request.password,
        state.clock.now(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Routes that need a session.
pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(logout))
        .routes(routes!(get_me))
        .routes(routes!(confirm_sudo))
}

/// The unauthenticated POSTs. `http::api_router` puts the per-IP limit on
/// this router. Passkey sign-in is here too, but not the per-account
/// password throttle: that counts wrong passwords only.
pub fn unauthenticated_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(login))
        .routes(routes!(set_password_with_access_link))
        .routes(routes!(passkeys::start_passkey_sign_in))
        .routes(routes!(passkeys::finish_passkey_sign_in))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verification_input_keeps_passwords_up_to_the_limit() {
        let at_limit = "é".repeat(password::MAX_LENGTH);
        assert_eq!(verification_input(&at_limit), at_limit);
    }

    #[test]
    fn verification_input_replaces_longer_passwords_with_a_placeholder() {
        let over_limit = "é".repeat(password::MAX_LENGTH + 1);
        assert_eq!(verification_input(&over_limit), "");
    }
}
