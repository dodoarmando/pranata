//! Whether a change may have the date it was given.

use anyhow::Context;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::Plan;
use crate::{
    ApiError,
    error::ProblemAbout,
    ids::ChangeId,
    population::{families::ResidentState, recap::ChangeKind},
};

/// The dates of what happened to one person, or to one Family, follow the order
/// in which it was recorded, because the recap replays them by it, and counts
/// whoever is in a Family where that was then:
///
/// - nobody's place changes before it last changed;
/// - nobody enters a Family before it came into being;
/// - a Family goes to another RT not before it came into being, last came to
///   another RT, or was last used again;
/// - one that nobody lives in any more is used again not before it last came to
///   another RT;
/// - one that is used again goes to another RT, with that or later, not before
///   the last of those who had it before left it: the recap would still have
///   them in it and count them as moved.
///
/// Whoever enters a Family that was used again is bound as the one who did that:
/// at an RT it had left by then it was the Family of others.
///
/// Otherwise an Internal Move does not bind who comes and goes, nor do those of
/// the household that has the Family now bind it: the Family's people go along,
/// so before its date they were where it was.
///
/// # Errors
/// 422 `event_date_too_early`, about the latest change that has to be before.
pub(super) async fn check_order(
    conn: &mut PgConnection,
    happened_on: Date,
    plan: &Plan,
) -> Result<(), ApiError> {
    let changing: Vec<Uuid> = plan
        .people
        .iter()
        .filter(|step| step.moves())
        .map(|step| step.resident.0)
        .collect();
    let entered: Vec<Uuid> = plan
        .people
        .iter()
        .filter_map(|step| step.enters().map(|family| family.0))
        .collect();
    let (mut relocated, mut used_again) = (Vec::new(), Vec::new());
    for step in &plan.families {
        let Some(before) = &step.before else { continue };
        if before.rt_id != step.after.rt_id {
            relocated.push(step.id.0);
        }
        if entered.contains(&step.id.0) {
            used_again.push(step.id.0);
        }
    }
    let brought: Vec<Uuid> = used_again
        .iter()
        .copied()
        .filter(|family| relocated.contains(family))
        .collect();
    // A row about a Family that was there and did not move by itself says that
    // it was used again.
    let later = sqlx::query!(
        "SELECT c.id, c.happened_on
         FROM population_changes c
         WHERE c.voided_at IS NULL AND c.happened_on > $1 AND (
             EXISTS (
                 SELECT 1 FROM population_change_residents r
                 WHERE r.change_id = c.id
                   AND (r.family_before, r.state_before)
                       IS DISTINCT FROM (r.family_after, r.state_after)
                   AND (r.resident_id = ANY($2)
                        OR (r.family_before = ANY($3) AND r.state_before = $4)
                        OR (r.family_before = ANY($5) AND r.state_before = $4 AND EXISTS (
                            SELECT 1 FROM population_change_families again
                            JOIN population_changes a ON a.id = again.change_id
                            WHERE again.family_id = r.family_before AND NOT again.created
                              AND a.kind <> $8 AND a.voided_at IS NULL AND a.seq > c.seq)))
             ) OR EXISTS (
                 SELECT 1 FROM population_change_families f
                 WHERE f.change_id = c.id
                   AND (f.family_id = ANY($5)
                        OR (f.created AND f.family_id = ANY($6))
                        OR (f.rt_before <> f.rt_after
                            AND (f.family_id = ANY($7)
                                 OR (f.family_id = ANY($6) AND EXISTS (
                                     SELECT 1 FROM population_change_families again
                                     JOIN population_changes a ON a.id = again.change_id
                                     WHERE again.family_id = f.family_id AND NOT again.created
                                       AND a.kind <> $8 AND a.voided_at IS NULL
                                       AND a.seq >= c.seq)))))
             ))
         ORDER BY c.happened_on DESC, c.seq DESC
         LIMIT 1",
        happened_on,
        &changing,
        &brought,
        ResidentState::Active.as_str(),
        &relocated,
        &entered,
        &used_again,
        ChangeKind::Move.as_str(),
    )
    .fetch_optional(conn)
    .await
    .context("looking for later changes")?;
    match later {
        None => Ok(()),
        Some(later) => {
            let refusal = ApiError::Unprocessable("event_date_too_early");
            Err(refusal.about(ProblemAbout {
                change_id: Some(ChangeId(later.id)),
                date: Some(later.happened_on),
                ..ProblemAbout::default()
            }))
        }
    }
}
