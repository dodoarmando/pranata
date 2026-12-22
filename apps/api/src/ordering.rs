//! Reordering ordered lists: the client sends the complete list of ids.

use std::collections::HashSet;

use anyhow::Context;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::writes::{self, enqueue_purge, lock_village};
use crate::{ApiError, ids::UserId};

/// A status-less ordered list that [`reorder`] can reorder. An implementation
/// holds its two queries, which `SQLx` needs as literals (D-39).
pub(crate) trait OrderedList {
    /// The `object_type` of its Audit Entries.
    const OBJECT_TYPE: &'static str;
    /// What the Audit Entry's summary calls the list.
    const PLURAL: &'static str;

    /// Every id, in order.
    fn ids(conn: &mut PgConnection) -> impl Future<Output = sqlx::Result<Vec<Uuid>>> + Send;

    /// Give each of `ids` the position at the same index of `positions`.
    fn set_positions(
        conn: &mut PgConnection,
        ids: &[Uuid],
        positions: &[i32],
    ) -> impl Future<Output = sqlx::Result<()>> + Send;
}

/// Put the list in the submitted order: one transaction, under the Village
/// lock, holds the positions, the Audit Entry and the cache purge job, whose
/// id is returned. `None` when `ids` is already the current order: nothing is
/// written.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current list; 404
/// `village_not_initialized`.
pub(crate) async fn reorder<L: OrderedList>(
    db: &PgPool,
    actor: UserId,
    ids: &[Uuid],
) -> Result<Option<i64>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = L::ids(&mut tx)
        .await
        .with_context(|| format!("reading the {}", L::PLURAL.to_lowercase()))?;
    check_order(ids, &current)?;
    if ids == current.as_slice() {
        tx.commit()
            .await
            .context("ending a reorder that changed nothing")?;
        return Ok(None);
    }
    let positions: Vec<i32> = (0..).take(ids.len()).collect();
    L::set_positions(&mut tx, ids, &positions)
        .await
        .with_context(|| format!("reordering the {}", L::PLURAL.to_lowercase()))?;
    writes::record_reorder(&mut tx, actor, L::OBJECT_TYPE, L::PLURAL).await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(Some(job))
}

/// A reorder must name every current id exactly once.
///
/// # Errors
/// 422 `order_mismatch` unless `submitted` and `current` hold the same ids,
/// each once.
pub fn check_order(submitted: &[Uuid], current: &[Uuid]) -> Result<(), ApiError> {
    let wanted: HashSet<&Uuid> = current.iter().collect();
    let given: HashSet<&Uuid> = submitted.iter().collect();
    if submitted.len() == current.len() && given.len() == submitted.len() && given == wanted {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("order_mismatch"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_any_permutation_and_nothing_else() {
        let (a, b, c) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        assert!(check_order(&[c, a, b], &[a, b, c]).is_ok());
        assert!(check_order(&[], &[]).is_ok());
        assert!(check_order(&[a, b], &[a, b, c]).is_err());
        assert!(check_order(&[a, b, c, c], &[a, b, c]).is_err());
        assert!(check_order(&[a, a, b], &[a, b, c]).is_err());
        assert!(check_order(&[a, b, Uuid::new_v4()], &[a, b, c]).is_err());
    }
}
