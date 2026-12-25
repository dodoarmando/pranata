//! Server-side sessions (D-30). The cookie carries a random token; the
//! database keeps only its SHA-256 plus the CSRF token for that session.

use anyhow::Context;
use axum::{
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, HeaderValue, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sqlx::{PgConnection, PgPool};
use time::{Duration, OffsetDateTime};

use super::{CurrentUser, hash_token, random_token};
use crate::{
    ApiError, AppState,
    access::{Permission, grants::Grants},
    config::ResidentData,
    ids::{RoleId, UserId},
};

/// Name of the session cookie.
pub const COOKIE_NAME: &str = "pranata_session";
/// Lifetime of a session without "remember me", counted from sign-in.
pub const SHORT_LIFETIME: Duration = Duration::hours(12);
/// Lifetime of a "remember me" session, sliding with activity.
pub const REMEMBER_LIFETIME: Duration = Duration::days(30);
/// A "remember me" session is renewed at most this often.
pub const RENEW_INTERVAL: Duration = Duration::hours(1);

/// Source of "now" for session expiry. Production uses [`SystemClock`]; tests
/// inject a fixed clock.
pub trait SessionClock: Send + Sync {
    fn now(&self) -> OffsetDateTime;
}

/// The real clock.
#[derive(Debug, Clone, Copy)]
pub struct SystemClock;

impl SessionClock for SystemClock {
    fn now(&self) -> OffsetDateTime {
        OffsetDateTime::now_utc()
    }
}

/// Marker that [`resolve`] puts in every request it handled. Extractors and the
/// CSRF guard require it, so a route mounted outside the guarded router fails
/// closed instead of authenticating on its own.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Resolved;

/// The error for code that needs a session but ran without [`resolve`].
pub(crate) fn not_resolved() -> ApiError {
    ApiError::Internal(anyhow::anyhow!(
        "session lookup requested on a route outside the guarded router"
    ))
}

/// A session found for a request, with the CSRF token that belongs to it.
#[derive(Clone)]
pub struct AuthSession {
    pub user: CurrentUser,
    pub csrf_token: String,
    pub(crate) token_hash: Vec<u8>,
    /// When the session last confirmed the password (D-31); `None` when it never did.
    pub reauthenticated_at: Option<OffsetDateTime>,
}

impl std::fmt::Debug for AuthSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthSession")
            .field("user", &self.user)
            .field("csrf_token", &"[redacted]")
            .field("token_hash", &"[redacted]")
            .field("reauthenticated_at", &self.reauthenticated_at)
            .finish()
    }
}

/// A session just created at sign-in.
pub struct NewSession {
    pub token: String,
    pub csrf_token: String,
}

impl std::fmt::Debug for NewSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NewSession")
            .field("token", &"[redacted]")
            .field("csrf_token", &"[redacted]")
            .finish()
    }
}

/// Create a session for `user`. Signing in counts as authenticating, so the
/// Sudo window opens at `now`.
///
/// # Errors
/// Fails when the insert or the random source fails.
pub async fn create(
    conn: &mut PgConnection,
    user: UserId,
    remember: bool,
    now: OffsetDateTime,
) -> anyhow::Result<NewSession> {
    let token = random_token()?;
    let csrf_token = random_token()?;
    let lifetime = if remember {
        REMEMBER_LIFETIME
    } else {
        SHORT_LIFETIME
    };
    sqlx::query!(
        "INSERT INTO sessions (token_hash, user_id, csrf_token, created_at, last_seen_at, expires_at, remember, reauthenticated_at)
         VALUES ($1, $2, $3, $4, $4, $5, $6, $4)",
        hash_token(&token),
        user.0,
        csrf_token,
        now,
        now + lifetime,
        remember,
    )
    .execute(conn)
    .await
    .context("inserting session")?;
    Ok(NewSession { token, csrf_token })
}

/// Delete a session by its token hash.
///
/// # Errors
/// Fails when the delete fails.
pub async fn delete(conn: &mut PgConnection, token_hash: &[u8]) -> anyhow::Result<()> {
    sqlx::query!("DELETE FROM sessions WHERE token_hash = $1", token_hash)
        .execute(conn)
        .await
        .context("deleting session")?;
    Ok(())
}

/// Whether a sign-in with these Permissions is limited to
/// [`SHORT_LIFETIME`], "remember me" or not (D-70).
pub(crate) fn is_short_lived(resident_data: ResidentData, permissions: &[Permission]) -> bool {
    resident_data != ResidentData::Off && permissions.iter().copied().any(Permission::is_population)
}

/// Look a session up. Returns `None` for unknown or expired tokens and for
/// deactivated Users. The flag says that a "remember me" session was renewed,
/// so the cookie should be re-issued.
///
/// A session that [`is_short_lived`] ends [`SHORT_LIFETIME`] after sign-in.
/// Sign-in already opens it without "remember me"; it is judged here too, for
/// a Permission given to a session that is already open.
async fn find(
    db: &PgPool,
    token: &str,
    now: OffsetDateTime,
    resident_data: ResidentData,
) -> anyhow::Result<Option<(AuthSession, bool)>> {
    let token_hash = hash_token(token);
    let Some(row) = sqlx::query!(
        r#"SELECT s.csrf_token, s.remember, s.reauthenticated_at, s.created_at, s.last_seen_at,
                  s.expires_at,
                  u.id AS "user_id: UserId", u.username, u.display_name,
                  r.id AS "role_id: RoleId", r.name AS role_name, r.is_administrator,
                  COALESCE(array_agg(rp.permission) FILTER (WHERE rp.permission IS NOT NULL), '{}')
                      AS "permissions!: Vec<String>"
           FROM sessions s
           JOIN users u ON u.id = s.user_id
           JOIN roles r ON r.id = u.role_id
           LEFT JOIN role_permissions rp ON rp.role_id = r.id
           WHERE s.token_hash = $1 AND u.is_active
           GROUP BY s.token_hash, u.id, r.id"#,
        token_hash,
    )
    .fetch_optional(db)
    .await
    .context("looking up session")?
    else {
        return Ok(None);
    };

    let grants = Grants::from_row(
        row.role_id,
        row.role_name,
        row.is_administrator,
        &row.permissions,
    );
    let short = is_short_lived(resident_data, &grants.permissions);
    if row.expires_at <= now || (short && row.created_at + SHORT_LIFETIME <= now) {
        delete(&mut *db.acquire().await?, &token_hash).await?;
        return Ok(None);
    }
    let renewed = !short && row.remember && now - row.last_seen_at >= RENEW_INTERVAL;
    if renewed {
        sqlx::query!(
            "UPDATE sessions SET last_seen_at = $2, expires_at = $3 WHERE token_hash = $1",
            token_hash,
            now,
            now + REMEMBER_LIFETIME,
        )
        .execute(db)
        .await
        .context("renewing session")?;
    }
    let session = AuthSession {
        user: CurrentUser {
            id: row.user_id,
            username: row.username,
            display_name: row.display_name,
            role: grants.role,
            permissions: grants.permissions,
        },
        csrf_token: row.csrf_token,
        token_hash,
        reauthenticated_at: row.reauthenticated_at,
    };
    Ok(Some((session, renewed)))
}

/// Read the session token from the `Cookie` headers.
#[must_use]
pub fn token_from_headers(headers: &HeaderMap) -> Option<String> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(name, value)| (name == COOKIE_NAME).then(|| value.to_owned()))
}

/// The `Set-Cookie` value that carries a session token. A "remember me"
/// session gets a `Max-Age`; without it the browser drops the cookie on exit.
#[must_use]
pub fn cookie_value(token: &str, remember: bool) -> HeaderValue {
    let max_age = if remember {
        format!("; Max-Age={}", REMEMBER_LIFETIME.whole_seconds())
    } else {
        String::new()
    };
    header_value(&format!(
        "{COOKIE_NAME}={token}; HttpOnly; Secure; SameSite=Lax; Path=/{max_age}"
    ))
}

/// The `Set-Cookie` value that removes the session cookie.
#[must_use]
pub fn clear_cookie_value() -> HeaderValue {
    header_value(&format!(
        "{COOKIE_NAME}=; HttpOnly; Secure; SameSite=Lax; Path=/; Max-Age=0"
    ))
}

fn header_value(text: &str) -> HeaderValue {
    // Tokens are base64url, so the text is always valid header ASCII.
    HeaderValue::from_str(text).expect("cookie text is visible ASCII")
}

/// Middleware that resolves the session cookie once per request and stores the
/// result in the request extensions (for [`CurrentUser`], the CSRF guard and
/// handlers). It also renews "remember me" sessions and re-issues their cookie.
/// Requests without a valid session pass through untouched; the extractor
/// decides whether that is an error.
pub async fn resolve(State(state): State<AppState>, mut request: Request, next: Next) -> Response {
    request.extensions_mut().insert(Resolved);
    let mut reissue = None;
    if let Some(token) = token_from_headers(request.headers()) {
        let now = state.clock.now();
        match find(&state.db, &token, now, state.config.resident_data).await {
            Ok(Some((session, renewed))) => {
                request.extensions_mut().insert(session);
                if renewed {
                    reissue = Some(token);
                }
            }
            Ok(None) => {}
            Err(error) => return ApiError::Internal(error).into_response(),
        }
    }
    let mut response = next.run(request).await;
    if let Some(token) = reissue
        && !response.headers().contains_key(header::SET_COOKIE)
    {
        response
            .headers_mut()
            .insert(header::SET_COOKIE, cookie_value(&token, true));
    }
    response
}

impl FromRequestParts<AppState> for AuthSession {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(from_extensions(parts))
    }
}

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = ApiError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &AppState,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> + Send {
        std::future::ready(from_extensions(parts).map(|session| session.user))
    }
}

/// The session `resolve` stored for this request. Fails closed (500) when
/// `resolve` did not run.
fn from_extensions(parts: &Parts) -> Result<AuthSession, ApiError> {
    if parts.extensions.get::<Resolved>().is_none() {
        return Err(not_resolved());
    }
    parts
        .extensions
        .get::<AuthSession>()
        .cloned()
        .ok_or(ApiError::Unauthorized("unauthenticated"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{Permission, RoleRef};

    #[test]
    fn auth_session_debug_hides_tokens() {
        let session = AuthSession {
            user: CurrentUser {
                id: UserId(uuid::Uuid::nil()),
                username: "budi".into(),
                display_name: "Budi".into(),
                role: RoleRef {
                    id: RoleId(uuid::Uuid::nil()),
                    name: "Administrator".into(),
                    is_administrator: true,
                },
                permissions: vec![Permission::VillageManage],
            },
            csrf_token: "csrf-secret".into(),
            token_hash: vec![1, 2, 3, 4],
            reauthenticated_at: None,
        };
        let dump = format!("{session:?}");
        assert!(!dump.contains("csrf-secret"));
        assert!(!dump.contains("[1, 2, 3, 4]"));
        assert!(dump.contains("budi"));
    }
}
