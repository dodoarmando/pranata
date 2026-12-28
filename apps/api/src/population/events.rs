//! The events and moves of one Resident (D-94): the dated changes that brought
//! them into the Village, took them out of it or took them elsewhere in it.
//! Nothing is said of anyone else in a change, and nothing of why one was
//! voided.

use anyhow::Context;
use serde::Serialize;
use sqlx::PgConnection;
use time::Date;
use utoipa::ToSchema;

use super::{places, prints::whole_place, recap::ChangeKind};
use crate::{content::iso_date, ids::ResidentId};

/// One event or move of a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PersonEvent {
    pub kind: ChangeKind,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub happened_on: Date,
    /// For a birth, a move, a split or a join the Hamlet and RT they were in
    /// after it. Otherwise where outside them they died, came from or went to,
    /// which is `null` when that was not noted.
    pub place: Option<String>,
    /// The change was wrong and what it did was put back.
    pub voided: bool,
}

/// Every event of `resident`, by the day it happened on and then in the order
/// of recording, voided ones included.
///
/// A change also concerns whoever stays where they are and only gets another
/// relationship, because the head went. That is no event of theirs. A move
/// takes everyone in it to another RT.
///
/// # Errors
/// Fails when a query fails or a stored word is unknown.
pub async fn of(db: &mut PgConnection, resident: ResidentId) -> anyhow::Result<Vec<PersonEvent>> {
    // A Family's RT changes only by a move after the lock, so at the time of a
    // change it was what the change gave it, or else what the next one that
    // stands found, or else what it is now.
    let rows = sqlx::query!(
        r#"SELECT c.kind, c.happened_on, c.place, c.voided_at IS NOT NULL AS "voided!",
                  COALESCE(
                      (SELECT f.rt_after FROM population_change_families f
                       WHERE f.change_id = c.id AND f.family_id = r.family_after),
                      (SELECT f.rt_before FROM population_change_families f
                       JOIN population_changes later ON later.id = f.change_id
                       WHERE f.family_id = r.family_after AND f.rt_before IS NOT NULL
                         AND later.seq > c.seq AND later.voided_at IS NULL
                       ORDER BY later.seq LIMIT 1),
                      (SELECT rt_id FROM families WHERE id = r.family_after)
                  ) AS "rt_id!"
           FROM population_change_residents r
           JOIN population_changes c ON c.id = r.change_id
           WHERE r.resident_id = $1
             AND (c.kind = $2 OR r.family_before IS NULL
                  OR (r.family_before, r.state_before) <> (r.family_after, r.state_after))
           ORDER BY c.happened_on, c.seq"#,
        resident.0,
        ChangeKind::Move.as_str(),
    )
    .fetch_all(&mut *db)
    .await
    .context("reading a person's events")?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let rts: Vec<_> = rows.iter().map(|row| row.rt_id).collect();
    let places = places(db, &rts).await?;
    let hamlet_term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_one(db)
        .await
        .context("reading the Hamlet term")?;
    rows.into_iter()
        .map(|row| {
            let kind = ChangeKind::from_db(&row.kind)?;
            let place = match kind {
                ChangeKind::Birth | ChangeKind::Move | ChangeKind::Regroup => {
                    let place = places.get(&row.rt_id).context("an RT has no place")?;
                    Some(whole_place(&hamlet_term, place))
                }
                ChangeKind::Death | ChangeKind::Arrival | ChangeKind::Departure => row.place,
            };
            Ok(PersonEvent {
                kind,
                happened_on: row.happened_on,
                place,
                voided: row.voided,
            })
        })
        .collect()
}
