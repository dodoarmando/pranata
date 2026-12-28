//! Whether a change can be voided while later ones stand.

use std::collections::HashSet;

use anyhow::Context;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::void::{Voided, VoidedPerson};
use crate::{
    ApiError,
    error::ProblemAbout,
    ids::{ChangeId, FamilyId},
    population::{
        families::{ResidentState, StoredFamily},
        recap::ChangeKind,
    },
};

/// Refuse while a later change stands that relies on this one, so that every
/// rule of [`super::order`] still holds between those that are left:
///
/// - one that did something to one of its people, unless their Family only took
///   them along;
/// - one that concerns a Family that it created, moved or used again;
/// - one that used a Family again that people would return to: another household
///   has it now;
/// - one that brought someone into a Family where only people lived whom the void
///   takes away. Without them it would have used the Family again, and it was not
///   dated as such.
///
/// # Errors
/// 409 `newer_change`, about the last of them.
pub(super) async fn refuse_newer(
    conn: &mut PgConnection,
    change: &Voided,
    families: &[StoredFamily],
) -> Result<(), ApiError> {
    let people: Vec<Uuid> = change.people.iter().map(|person| person.id.0).collect();
    let changed: Vec<Uuid> = change.families.iter().map(|family| family.id.0).collect();
    let returned: Vec<Uuid> = change
        .people
        .iter()
        .filter_map(|person| person.returns_to().map(|family| family.0))
        .collect();
    let newer = sqlx::query!(
        "SELECT c.id, c.seq, c.happened_on
         FROM population_changes c
         WHERE c.voided_at IS NULL AND c.seq > $1 AND (
             EXISTS (
                 SELECT 1 FROM population_change_residents r
                 WHERE r.change_id = c.id
                   AND (r.family_before = ANY($3) OR r.family_after = ANY($3)
                        OR (r.resident_id = ANY($2)
                            AND (r.family_before, r.state_before, r.relationship_before)
                                IS DISTINCT FROM
                                (r.family_after, r.state_after, r.relationship_after)))
             ) OR EXISTS (
                 SELECT 1 FROM population_change_families f
                 WHERE f.change_id = c.id
                   AND f.family_id = ANY($4) AND NOT f.created AND c.kind <> $5
             ))
         ORDER BY c.seq DESC
         LIMIT 1",
        change.seq,
        &people,
        &changed,
        &returned,
        ChangeKind::Move.as_str(),
    )
    .fetch_optional(&mut *conn)
    .await
    .context("looking for newer changes")?
    .map(|row| (row.seq, ChangeId(row.id), row.happened_on));
    let relied_on = relied_on(conn, change, families).await?;
    match newer.into_iter().chain(relied_on).max_by_key(|one| one.0) {
        None => Ok(()),
        Some((_, id, happened_on)) => Err(ApiError::Conflict("newer_change").about(ProblemAbout {
            change_id: Some(id),
            date: Some(happened_on),
            ..ProblemAbout::default()
        })),
    }
}

/// The last later change that brought someone into a Family where, but for the
/// people of `change`, nobody lived.
async fn relied_on(
    conn: &mut PgConnection,
    change: &Voided,
    families: &[StoredFamily],
) -> anyhow::Result<Option<(i64, ChangeId, Date)>> {
    let entered: HashSet<FamilyId> = change
        .people
        .iter()
        .filter_map(VoidedPerson::entered)
        .collect();
    let mut last: Option<(i64, ChangeId, Date)> = None;
    for family in families.iter().filter(|one| entered.contains(&one.id)) {
        let mut living: HashSet<Uuid> = family
            .members
            .iter()
            .filter(|member| member.is_active())
            .filter(|member| change.people.iter().all(|person| person.id != member.id))
            .map(|member| member.id.0)
            .collect();
        let later = sqlx::query!(
            r#"SELECT c.id, c.seq, c.happened_on,
                      COALESCE(array_agg(r.resident_id)
                               FILTER (WHERE r.family_after = $2 AND r.state_after = $3), '{}')
                          AS "came!",
                      COALESCE(array_agg(r.resident_id)
                               FILTER (WHERE r.family_before = $2 AND r.state_before = $3), '{}')
                          AS "went!"
               FROM population_changes c
               JOIN population_change_residents r ON r.change_id = c.id
               WHERE c.voided_at IS NULL AND c.seq > $1 AND $2 IN (r.family_before, r.family_after)
                 AND (r.family_before, r.state_before)
                     IS DISTINCT FROM (r.family_after, r.state_after)
               GROUP BY c.id
               ORDER BY c.seq DESC"#,
            change.seq,
            family.id.0,
            ResidentState::Active.as_str(),
        )
        .fetch_all(&mut *conn)
        .await
        .context("reading who came and went since")?;
        // Back from who lives there now to who did before each of them.
        for row in later {
            living.retain(|resident| !row.came.contains(resident));
            living.extend(row.went);
            let is_last = last.is_none_or(|(seq, ..)| seq < row.seq);
            if !row.came.is_empty() && living.is_empty() && is_last {
                last = Some((row.seq, ChangeId(row.id), row.happened_on));
            }
        }
    }
    Ok(last)
}
