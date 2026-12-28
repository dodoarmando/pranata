//! The one row that says what this database holds and whether its Baseline is
//! locked. It appears with the first write, so a server whose switch was set
//! wrong and never written to can still be set right.

use anyhow::Context;
use serde::Serialize;
use sqlx::{Connection, PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;

use super::access::Mode;
use crate::{ApiError, content::iso_date_opt};

/// What the population screens need to know before they show anything.
#[derive(Debug, Serialize, ToSchema)]
pub struct PopulationStatus {
    pub mode: Mode,
    /// Whether the Baseline is locked.
    pub locked: bool,
    /// The first month that is recapped, by its first day; `null` before the
    /// lock.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub first_month: Option<Date>,
    /// Whether the lock can still be undone.
    pub can_undo: bool,
}

/// The lock, as a transaction that holds it finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LockedState {
    /// The first day of the first month that is recapped.
    pub first_month: Date,
    /// When something was first recorded after the lock, which ends its undo.
    pub first_change_at: Option<OffsetDateTime>,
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
    let lock = sqlx::query!(
        r#"SELECT first_month,
                  first_change_at IS NULL AND NOT EXISTS (
                      SELECT 1 FROM recap_months WHERE state <> 'baseline'
                  ) AS "can_undo!"
           FROM population_state WHERE locked_at IS NOT NULL"#
    )
    .fetch_optional(db)
    .await?;
    Ok(PopulationStatus {
        mode,
        locked: lock.is_some(),
        can_undo: lock.as_ref().is_some_and(|lock| lock.can_undo),
        first_month: lock.and_then(|lock| lock.first_month),
    })
}

/// Whether the Baseline is locked.
///
/// # Errors
/// Fails when the query fails.
pub async fn is_locked(conn: &mut PgConnection) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM population_state WHERE locked_at IS NOT NULL)
               AS "locked!""#
    )
    .fetch_one(conn)
    .await
}

fn check_mode(stored: &str, mode: Mode) -> Result<(), ApiError> {
    if stored == mode.as_str() {
        Ok(())
    } else {
        Err(ApiError::Forbidden("resident_data_mode_mismatch"))
    }
}

/// Create the row with `mode` if this is the first write, and hold it `FOR
/// SHARE`. Tells whether the Baseline is locked.
async fn share(conn: &mut PgConnection, mode: Mode) -> Result<bool, ApiError> {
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
    check_mode(&row.mode, mode)?;
    Ok(row.locked)
}

/// Hold the row, if there is one, `FOR UPDATE`. `None` while the Baseline is
/// not locked.
async fn hold(conn: &mut PgConnection, mode: Mode) -> Result<Option<LockedState>, ApiError> {
    let Some(row) =
        sqlx::query!("SELECT mode, first_month, first_change_at FROM population_state FOR UPDATE")
            .fetch_optional(conn)
            .await?
    else {
        return Ok(None);
    };
    check_mode(&row.mode, mode)?;
    // The database keeps it beside `locked_at`.
    Ok(row.first_month.map(|first_month| LockedState {
        first_month,
        first_change_at: row.first_change_at,
    }))
}

/// What locking the Baseline does first. It creates the row with `mode` if there
/// was no write yet, and holds it `FOR UPDATE`, so it waits for every write that
/// still runs.
///
/// # Errors
/// 403 `resident_data_mode_mismatch`; 409 `population_locked`.
pub async fn begin_lock(conn: &mut PgConnection, mode: Mode) -> Result<(), ApiError> {
    // An `UPDATE` would find nothing before the first write is committed. This
    // waits for that one too.
    let row = sqlx::query!(
        r#"INSERT INTO population_state (mode) VALUES ($1)
           ON CONFLICT (id) DO UPDATE SET id = population_state.id
           RETURNING mode, locked_at IS NOT NULL AS "locked!""#,
        mode.as_str()
    )
    .fetch_one(conn)
    .await
    .context("holding the state")?;
    check_mode(&row.mode, mode)?;
    if row.locked {
        Err(ApiError::Conflict("population_locked"))
    } else {
        Ok(())
    }
}

/// What every transaction that only happens before the lock does first. It
/// creates the row with `mode` if this is the first write, and holds it `FOR
/// SHARE`, so writes run beside each other while locking the Baseline waits
/// for them.
///
/// # Errors
/// 403 `resident_data_mode_mismatch`; 409 `population_locked`.
pub async fn begin_write(conn: &mut PgConnection, mode: Mode) -> Result<(), ApiError> {
    if share(conn, mode).await? {
        Err(ApiError::Conflict("population_locked"))
    } else {
        Ok(())
    }
}

/// What every transaction that needs the lock does first: dated changes,
/// closing and sending a month, and the undo. It holds the row `FOR UPDATE`,
/// so they run one at a time.
///
/// # Errors
/// 403 `resident_data_mode_mismatch`; 409 `population_not_locked`.
pub async fn begin_locked(conn: &mut PgConnection, mode: Mode) -> Result<LockedState, ApiError> {
    hold(conn, mode)
        .await?
        .ok_or(ApiError::Conflict("population_not_locked"))
}

/// What a correction and a Temporary Stay do first, before and after the lock.
/// Before it they hold the row as [`begin_write`] does, and get `None`; after
/// it as [`begin_locked`] does.
///
/// # Errors
/// 403 `resident_data_mode_mismatch`.
pub async fn begin_any(
    conn: &mut PgConnection,
    mode: Mode,
) -> Result<Option<LockedState>, ApiError> {
    // Two that share the row and then both want it alone would wait for each
    // other, so a share that finds the lock is given back first.
    let mut shared = conn.begin().await?;
    if !share(&mut shared, mode).await? {
        shared.commit().await?;
        return Ok(None);
    }
    shared.rollback().await?;
    hold(conn, mode).await
}

/// Note that something was recorded after the lock, which ends its undo. Only
/// the first one counts. Every dated change calls it, and every correction of
/// a sex or citizenship, holding the row.
///
/// # Errors
/// Fails when the query fails.
pub async fn mark_changed(conn: &mut PgConnection, now: OffsetDateTime) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE population_state SET first_change_at = $1
         WHERE locked_at IS NOT NULL AND first_change_at IS NULL",
        now
    )
    .execute(conn)
    .await
    .context("marking the first change")?;
    Ok(())
}
