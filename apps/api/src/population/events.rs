//! The events and moves of one Resident (D-94): the dated changes that brought
//! them into the Village, took them out of it or took them elsewhere in it.
//! Nothing is said of anyone else in a change, and nothing of why one was
//! voided.

use anyhow::Context;
use serde::Serialize;
use sqlx::PgConnection;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{families::ResidentState, places, prints::whole_place, recap::ChangeKind};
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
    /// Someone was missing in the records, or should never have been there.
    pub record_correction: bool,
    /// The change was wrong and what it did was put back.
    pub voided: bool,
}

/// Every event of `resident`, by the day it happened on and then in the order
/// of recording, voided ones included.
///
/// A change also concerns whoever stays where they are and only gets another
/// relationship, because the head went. That is no event of theirs. A move is one
/// of everybody who was in the Family on its day. Whom it was recorded with does
/// not tell that: someone's entry into the Family or their leaving it may have been
/// voided or recorded since.
///
/// That is by date. The recap replays a month in the order of recording, so its
/// notes can count someone as moved who is not told of it here.
///
/// # Errors
/// Fails when a query fails or a stored word is unknown.
pub async fn of(db: &mut PgConnection, resident: ResidentId) -> anyhow::Result<Vec<PersonEvent>> {
    let changes = changes_of(db, resident).await?;
    let now = sqlx::query_scalar!(
        "SELECT family_id FROM residents WHERE id = $1 AND state = $2",
        resident.0,
        ResidentState::Active.as_str(),
    )
    .fetch_optional(&mut *db)
    .await
    .context("reading a person's Family")?;
    let moves = moves_of(db, &changes, now).await?;
    if changes.is_empty() && moves.is_empty() {
        return Ok(Vec::new());
    }

    let rts: Vec<Uuid> = changes
        .iter()
        .map(|change| change.rt_id)
        .chain(moves.iter().map(|moved| moved.rt_id))
        .collect();
    let places = places(db, &rts).await?;
    let hamlet_term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_one(db)
        .await
        .context("reading the Hamlet term")?;
    let home = |rt: Uuid| -> anyhow::Result<String> {
        let place = places.get(&rt).context("an RT has no place")?;
        Ok(whole_place(&hamlet_term, place))
    };

    let mut events = Vec::with_capacity(changes.len() + moves.len());
    for change in changes {
        let kind = ChangeKind::from_db(&change.kind)?;
        let place = match kind {
            ChangeKind::Birth | ChangeKind::Move | ChangeKind::Regroup => Some(home(change.rt_id)?),
            ChangeKind::Death | ChangeKind::Arrival | ChangeKind::Departure => change.place,
        };
        let event = PersonEvent {
            kind,
            happened_on: change.happened_on,
            place,
            record_correction: change.record_correction,
            voided: change.voided,
        };
        events.push((change.seq, event));
    }
    for moved in moves {
        let event = PersonEvent {
            kind: ChangeKind::Move,
            happened_on: moved.happened_on,
            place: Some(home(moved.rt_id)?),
            record_correction: moved.record_correction,
            voided: moved.void_seq.is_some(),
        };
        events.push((moved.seq, event));
    }
    events.sort_by_key(|(seq, event)| (event.happened_on, *seq));
    Ok(events.into_iter().map(|(_, event)| event).collect())
}

/// A change that brought the person into the Village, out of it, or to another
/// Family.
struct Change {
    seq: i64,
    kind: String,
    happened_on: Date,
    /// Outside the Village.
    place: Option<String>,
    record_correction: bool,
    voided: bool,
    /// The Family they lived in before and after; `None` is not in the Village.
    before: Option<Uuid>,
    after: Option<Uuid>,
    /// Where the Family was that they came to or went from.
    rt_id: Uuid,
}

/// The [`Change`]s of `resident`, by date and then in the order of recording.
async fn changes_of(db: &mut PgConnection, resident: ResidentId) -> anyhow::Result<Vec<Change>> {
    // A Family is where the change brought it, or else where the last one before
    // it did that stood then, or else where the next one that stands found it, or
    // else where it is now.
    sqlx::query_as!(
        Change,
        r#"SELECT c.seq, c.kind, c.happened_on, c.place, c.record_correction,
                  c.voided_at IS NOT NULL AS "voided!",
                  CASE WHEN r.state_before = $3 THEN r.family_before END AS before,
                  CASE WHEN r.state_after = $3 THEN r.family_after END AS after,
                  COALESCE(
                      (SELECT f.rt_after FROM population_change_families f
                       WHERE f.change_id = c.id AND f.family_id = r.family_after),
                      (SELECT f.rt_after FROM population_change_families f
                       JOIN population_changes earlier ON earlier.id = f.change_id
                       WHERE f.family_id = r.family_after
                         AND (earlier.happened_on, earlier.seq) < (c.happened_on, c.seq)
                         AND (earlier.voided_at IS NULL
                              OR (earlier.seq < c.seq AND earlier.void_seq > c.seq))
                       ORDER BY earlier.happened_on DESC, earlier.seq DESC LIMIT 1),
                      (SELECT f.rt_before FROM population_change_families f
                       JOIN population_changes later ON later.id = f.change_id
                       WHERE f.family_id = r.family_after AND f.rt_before IS NOT NULL
                         AND (later.happened_on, later.seq) > (c.happened_on, c.seq)
                         AND later.voided_at IS NULL
                       ORDER BY later.happened_on, later.seq LIMIT 1),
                      (SELECT rt_id FROM families WHERE id = r.family_after)
                  ) AS "rt_id!"
           FROM population_change_residents r
           JOIN population_changes c ON c.id = r.change_id
           WHERE r.resident_id = $1 AND c.kind <> $2
             AND (r.family_before, r.state_before)
                 IS DISTINCT FROM (r.family_after, r.state_after)
           ORDER BY c.happened_on, c.seq"#,
        resident.0,
        ChangeKind::Move.as_str(),
        ResidentState::Active.as_str(),
    )
    .fetch_all(db)
    .await
    .context("reading a person's changes")
}

/// An Internal Move of one Family.
struct Move {
    seq: i64,
    happened_on: Date,
    record_correction: bool,
    void_seq: Option<i64>,
    family_id: Uuid,
    /// Where it went.
    rt_id: Uuid,
}

/// The moves that someone with these `changes`, who lives in the Family `now`,
/// went along with.
async fn moves_of(
    db: &mut PgConnection,
    changes: &[Change],
    now: Option<Uuid>,
) -> anyhow::Result<Vec<Move>> {
    let families: Vec<Uuid> = changes
        .iter()
        .flat_map(|change| [change.before, change.after])
        .chain([now])
        .flatten()
        .collect();
    let mut moves = sqlx::query_as!(
        Move,
        "SELECT c.seq, c.happened_on, c.record_correction, c.void_seq, f.family_id,
                f.rt_after AS rt_id
         FROM population_change_families f
         JOIN population_changes c ON c.id = f.change_id
         WHERE f.family_id = ANY($1) AND c.kind = $2",
        &families,
        ChangeKind::Move.as_str(),
    )
    .fetch_all(db)
    .await
    .context("reading the moves of a person's Families")?;
    moves.retain(|moved| family_at(moved, changes, now) == Some(moved.family_id));
    Ok(moves)
}

/// The Family someone lived in when `moved` happened. Only what stands says so:
/// a void says that a change never was. The dates of what stands follow the order
/// in which it was recorded.
fn family_at(moved: &Move, changes: &[Change], now: Option<Uuid>) -> Option<Uuid> {
    let mut standing = changes.iter().filter(|change| !change.voided);
    // What was recorded once the move was voided says nothing about it.
    let before = standing.clone().rfind(|change| {
        (change.happened_on, change.seq) < (moved.happened_on, moved.seq)
            && moved.void_seq.is_none_or(|void| change.seq < void)
    });
    match before {
        Some(change) => change.after,
        None => standing.next().map_or(now, |change| change.before),
    }
}
