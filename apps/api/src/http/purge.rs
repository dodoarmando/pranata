use std::time::Duration;

use crate::AppState;

/// How long a save waits for the web server to drop its cached pages.
const INLINE_PURGE_TIMEOUT: Duration = Duration::from_secs(2);

/// D-12: the next public request after a save must already be fresh, so the
/// purge runs before the answer instead of waiting for the job worker. When it
/// fails the queued job stays as the retry; when it works that job (and only that
/// one: another save's job may still be waiting for its own purge) is redundant
/// and is marked done.
pub async fn purge_now(state: &AppState, job_id: i64) {
    match tokio::time::timeout(INLINE_PURGE_TIMEOUT, state.purger.purge_all()).await {
        Ok(Ok(())) => {
            let done = sqlx::query!(
                "UPDATE jobs SET done_at = now()
                 WHERE id = $1 AND done_at IS NULL AND failed_at IS NULL
                   AND locked_until IS NULL",
                job_id,
            )
            .execute(&state.db)
            .await;
            if let Err(error) = done {
                tracing::warn!(%error, "could not mark the purge job done; it will run harmlessly");
            }
        }
        Ok(Err(error)) => {
            tracing::warn!(%error, "inline cache purge failed; the queued job will retry");
        }
        Err(_) => tracing::warn!("inline cache purge timed out; the queued job will retry"),
    }
}

/// Finish an admin write: purge for a change that queued a job, and hand back
/// the value to answer with. A write that changed nothing purges nothing.
pub async fn settle<T>(state: &AppState, outcome: crate::writes::Outcome<T>) -> T {
    if let Some(job_id) = outcome.purge_job() {
        purge_now(state, job_id).await;
    }
    outcome.into_value()
}
