//! Rules every admin write shares: the cache purge job, the Village lock and
//! the single field error (D-35, D-12).

use anyhow::Context;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;

use crate::audit::{self, AuditAction, NewAuditEntry};
use crate::ids::UserId;
use crate::jobs::{self, Job};
use crate::{ApiError, FieldError};

/// Queue a public cache purge in the transaction that carries the change.
/// Returns the job's id for `http::purge::purge_now`.
///
/// # Errors
/// Fails when the insert fails.
pub async fn enqueue_purge(conn: &mut PgConnection) -> Result<i64, ApiError> {
    Ok(jobs::enqueue(conn, Job::PurgePublicCache, OffsetDateTime::now_utc()).await?)
}

/// Serialise writes on the Village row. Taken before any row of the list
/// being written.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn lock_village(conn: &mut PgConnection) -> Result<(), ApiError> {
    sqlx::query_scalar!("SELECT id FROM village WHERE id = 1 FOR UPDATE")
        .fetch_optional(conn)
        .await
        .context("locking the village")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    Ok(())
}

/// Public reads answer 404 before setup, like R1-B's. Call it before
/// validating anything else of the request.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn ensure_village(db: &PgPool) -> Result<(), ApiError> {
    sqlx::query_scalar!("SELECT id FROM village WHERE id = 1")
        .fetch_optional(db)
        .await
        .context("reading the village")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    Ok(())
}

/// Record a reorder on the list's own object type: one `Update` entry with
/// `object_id = "order"` and the summary "{list} reordered" (see the
/// [`audit`] module doc).
///
/// # Errors
/// Fails when the insert fails.
pub async fn record_reorder(
    conn: &mut PgConnection,
    actor: UserId,
    object_type: &str,
    list: &str,
) -> Result<(), ApiError> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type,
            object_id: "order".to_owned(),
            summary: format!("{list} reordered"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    Ok(())
}

/// End a write that changed nothing: commit the empty transaction, which
/// releases its locks, and answer with the current value. Call it before any
/// Audit Entry or purge job is written.
///
/// # Errors
/// Fails when the commit fails.
pub async fn unchanged<T>(
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    value: T,
) -> Result<Outcome<T>, ApiError> {
    tx.commit()
        .await
        .context("ending a write that changed nothing")?;
    Ok(Outcome::Unchanged(value))
}

/// Tell an absent key (`None`, with `#[serde(default)]`) from a `null`
/// (`Some(None)`) in a field of type `Option<Option<T>>`.
///
/// # Errors
/// Fails when the value is neither `null` nor a `T`.
pub fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// A single field error, as the 422 problem lists it.
#[must_use]
pub fn invalid(field: &str, code: &str) -> FieldError {
    FieldError {
        field: field.to_owned(),
        code: code.to_owned(),
    }
}

/// How an admin write ended. A write that changes nothing commits nothing: no
/// Audit Entry and no purge job, and the answer is still the current value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    /// The write changed the stored fields. `purge_job` is the job queued in
    /// the same transaction, when the change is public.
    Changed { value: T, purge_job: Option<i64> },
    /// Nothing differed; the current value.
    Unchanged(T),
}

impl<T> Outcome<T> {
    /// The value to answer with.
    #[must_use]
    pub fn into_value(self) -> T {
        match self {
            Self::Changed { value, .. } | Self::Unchanged(value) => value,
        }
    }

    /// The job to hand to `http::purge::purge_now`, if any.
    #[must_use]
    pub const fn purge_job(&self) -> Option<i64> {
        match self {
            Self::Changed { purge_job, .. } => *purge_job,
            Self::Unchanged(_) => None,
        }
    }
}
