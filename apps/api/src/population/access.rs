//! What stands before every population endpoint (D-65, D-67): the sign-in,
//! the switch, and the kind of data this database holds.

use axum::{extract::FromRequestParts, http::request::Parts};
use serde::Serialize;
use utoipa::ToSchema;

use super::state;
use crate::{
    ApiError, AppState,
    access::Permission,
    auth::{CurrentUser, session::AuthSession},
    config::ResidentData,
};

/// Whose residents a database holds. The two never mix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Invented people only.
    Demo,
    /// A village's own residents.
    Real,
}

impl Mode {
    /// The mode the switch asks for; `None` while it is off.
    #[must_use]
    pub const fn of(switch: ResidentData) -> Option<Self> {
        match switch {
            ResidentData::Off => None,
            ResidentData::Demo => Some(Self::Demo),
            ResidentData::Real => Some(Self::Real),
        }
    }

    /// The name stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Demo => "demo",
            Self::Real => "real",
        }
    }
}

/// Whether this server may show the residents its database holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Showing {
    /// It may, and works in this mode.
    Open(Mode),
    /// The switch is off.
    Off,
    /// The database holds the other kind of data than the switch asks for.
    Mismatch,
}

impl Showing {
    /// The one place that decides it, for the population endpoints and for
    /// everything else that shows personal data: the Audit Log and the
    /// dashboard.
    ///
    /// # Errors
    /// Fails when the query fails; nothing personal may be shown then.
    pub async fn of(app: &AppState) -> Result<Self, sqlx::Error> {
        let Some(mode) = Mode::of(app.config.resident_data) else {
            return Ok(Self::Off);
        };
        Ok(if state::holds_other(&app.db, mode).await? {
            Self::Mismatch
        } else {
            Self::Open(mode)
        })
    }
}

/// A signed-in User on an Installation that holds population data, as an
/// extractor. It does not check a Permission: each handler calls
/// [`Population::require`] before it reads anything else.
///
/// It answers, in this order: 401 `unauthenticated`, 403
/// `resident_data_disabled`, 403 `resident_data_mode_mismatch`.
#[derive(Debug)]
pub struct Population {
    pub session: AuthSession,
    pub mode: Mode,
}

impl Population {
    /// Check one Permission.
    ///
    /// # Errors
    /// 403 `permission_denied` when the User's Role does not grant it.
    pub fn require(&self, permission: Permission) -> Result<(), ApiError> {
        self.session.user.require(permission)
    }

    /// The signed-in User.
    #[must_use]
    pub fn user(&self) -> &CurrentUser {
        &self.session.user
    }
}

impl FromRequestParts<AppState> for Population {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let session = AuthSession::from_request_parts(parts, state).await?;
        match Showing::of(state).await? {
            Showing::Open(mode) => Ok(Self { session, mode }),
            Showing::Off => Err(ApiError::Forbidden("resident_data_disabled")),
            Showing::Mismatch => Err(ApiError::Forbidden("resident_data_mode_mismatch")),
        }
    }
}
