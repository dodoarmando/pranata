//! The one row that says what this database holds and whether its Baseline is
//! locked. It appears with the first write, so a server whose switch was set
//! wrong and never written to can still be set right.

use serde::Serialize;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;

use super::access::Mode;
use crate::ApiError;

/// What the population screens need to know before they show anything.
#[derive(Debug, Serialize, ToSchema)]
pub struct PopulationStatus {
    pub mode: Mode,
    /// Whether the Baseline is locked.
    pub locked: bool,
}

/// Whether the database holds the other kind of data than `mode`. Refused
/// both ways: a real village's backup restored on a `demo` server is the
/// likelier accident.
///
/// # Errors
/// Fails when the query fails.
pub async fn holds_other(db: &PgPool, mode: Mode) -> Result<bool, sqlx::Error> {
    let held = sqlx::query_scalar!("SELECT mode FROM population_state")
        .fetch_optional(db)
        .await?;
    Ok(held.is_some_and(|held| held != mode.as_str()))
}

/// The mode of this server and the state of the lock.
///
/// # Errors
/// Fails when the query fails.
pub async fn status(db: &PgPool, mode: Mode) -> Result<PopulationStatus, sqlx::Error> {
    let locked = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM population_state WHERE locked_at IS NOT NULL)
               AS "locked!""#
    )
    .fetch_one(db)
    .await?;
    Ok(PopulationStatus { mode, locked })
}

/// What every transaction that writes population data does first. It creates
/// the row with `mode` if this is the first write, and holds it `FOR SHARE`,
/// so writes run beside each other while locking the Baseline waits for them.
///
/// # Errors
/// 403 `resident_data_mode_mismatch`; 409 `population_locked`.
pub async fn begin_write(conn: &mut PgConnection, mode: Mode) -> Result<(), ApiError> {
    sqlx::query!(
        "INSERT INTO population_state (mode) VALUES ($1) ON CONFLICT (id) DO NOTHING",
        mode.as_str()
    )
    .execute(&mut *conn)
    .await?;
    let row = sqlx::query!(
        r#"SELECT mode, locked_at IS NOT NULL AS "locked!" FROM population_state FOR SHARE"#
    )
    .fetch_one(conn)
    .await?;
    if row.mode != mode.as_str() {
        Err(ApiError::Forbidden("resident_data_mode_mismatch"))
    } else if row.locked {
        Err(ApiError::Conflict("population_locked"))
    } else {
        Ok(())
    }
}
