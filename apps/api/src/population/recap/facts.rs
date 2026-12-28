//! Reads what the open months are computed from.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Context;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::{Change, ChangeKind, Facts, Month, Person, Void};
use crate::{
    ids::{ChangeId, FamilyId, ResidentId},
    population::{
        Counted,
        families::ResidentState,
        lists::{Citizenship, Sex},
    },
};

/// The people of the last stored month and everything that no stored month
/// counted. Call it in a transaction that reads one moment, or that holds the
/// lock. It fails before the lock, when no month is stored.
///
/// # Errors
/// Fails when a query fails, or a stored word is unknown.
pub async fn facts(conn: &mut PgConnection) -> anyhow::Result<Facts> {
    let stored = last_stored(conn).await?;
    let book = book(conn, stored).await?;
    let changes = changes(conn).await?;
    let concerned = book
        .keys()
        .copied()
        .chain(changes.iter().flat_map(|c| c.people.iter().map(|p| p.0)))
        .collect();
    Ok(Facts {
        first_open: Month::of(stored).next(),
        people: people(conn, &concerned).await?,
        family_hamlets: family_hamlets(conn).await?,
        book,
        changes,
    })
}

/// The month after the last stored one. It fails before the lock, as [`facts`]
/// does.
///
/// # Errors
/// Fails when the query fails.
pub async fn first_open(conn: &mut PgConnection) -> anyhow::Result<Month> {
    Ok(Month::of(last_stored(conn).await?).next())
}

async fn last_stored(conn: &mut PgConnection) -> anyhow::Result<Date> {
    sqlx::query_scalar!("SELECT max(month) FROM recap_months")
        .fetch_one(conn)
        .await
        .context("reading the last stored month")?
        .context("no month is stored, not even the Baseline")
}

fn sex(word: &str) -> anyhow::Result<Sex> {
    Sex::from_word(word).context("unknown stored sex")
}

fn citizenship(word: Option<&str>) -> anyhow::Result<Citizenship> {
    word.and_then(Citizenship::from_word)
        .context("unknown stored citizenship")
}

/// Everyone the stored `month` counted at its end.
async fn book(
    conn: &mut PgConnection,
    month: Date,
) -> anyhow::Result<BTreeMap<ResidentId, Counted>> {
    sqlx::query!(
        "SELECT resident_id, family_id, hamlet_id, sex, citizenship
         FROM recap_people WHERE month = $1",
        month
    )
    .fetch_all(conn)
    .await
    .context("reading the people of the last stored month")?
    .into_iter()
    .map(|row| {
        let counted = Counted {
            family: FamilyId(row.family_id),
            hamlet: row.hamlet_id,
            sex: sex(&row.sex)?,
            citizenship: citizenship(Some(&row.citizenship))?,
        };
        Ok((ResidentId(row.resident_id), counted))
    })
    .collect()
}

/// The changes that stand and that no stored month counted, and those whose
/// void none counted though it counted them.
async fn changes(conn: &mut PgConnection) -> anyhow::Result<Vec<Change>> {
    let rows = sqlx::query!(
        "SELECT id, seq, kind, happened_on, record_correction, counted_in, void_seq,
                void_counted_in
         FROM population_changes
         WHERE (counted_in IS NULL) = (voided_at IS NULL) AND void_counted_in IS NULL
         ORDER BY seq"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the changes to count")?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut people = moved_people(conn, &ids).await?;
    let mut families = moved_families(conn, &ids).await?;
    rows.into_iter()
        .map(|row| {
            Ok(Change {
                id: ChangeId(row.id),
                seq: row.seq,
                kind: ChangeKind::from_db(&row.kind)?,
                happened_on: row.happened_on,
                record_correction: row.record_correction,
                people: people.remove(&row.id).unwrap_or_default(),
                families: families.remove(&row.id).unwrap_or_default(),
                counted_in: row.counted_in.map(Month::of),
                void: row.void_seq.map(|seq| Void {
                    seq,
                    counted_in: row.void_counted_in.map(Month::of),
                }),
            })
        })
        .collect()
}

type MovedPerson = (ResidentId, Option<FamilyId>, Option<FamilyId>);

/// Who came, went or changed Family with each of `changes`. The recap knows
/// only those in the Village, so someone who died or left is in no Family.
async fn moved_people(
    conn: &mut PgConnection,
    changes: &[Uuid],
) -> anyhow::Result<HashMap<Uuid, Vec<MovedPerson>>> {
    let active = ResidentState::Active.as_str();
    let rows = sqlx::query!(
        r#"SELECT change_id, resident_id,
                  CASE WHEN state_before = $2 THEN family_before END AS family_before,
                  CASE WHEN state_after = $2 THEN family_after END AS family_after
           FROM population_change_residents WHERE change_id = ANY($1)"#,
        changes,
        active,
    )
    .fetch_all(conn)
    .await
    .context("reading whom the changes moved")?;
    let mut people: HashMap<Uuid, Vec<MovedPerson>> = HashMap::new();
    for row in rows {
        people.entry(row.change_id).or_default().push((
            ResidentId(row.resident_id),
            row.family_before.map(FamilyId),
            row.family_after.map(FamilyId),
        ));
    }
    Ok(people)
}

/// The Families that each of `changes` brought to another RT. One that is only
/// used again where it is now is not among them, so whoever arrives in it counts
/// where it was on that date.
async fn moved_families(
    conn: &mut PgConnection,
    changes: &[Uuid],
) -> anyhow::Result<HashMap<Uuid, Vec<(FamilyId, Uuid, Uuid)>>> {
    let rows = sqlx::query!(
        r#"SELECT f.change_id, f.family_id,
                  COALESCE(rw1.parent_id, rt1.parent_id) AS "before!",
                  COALESCE(rw2.parent_id, rt2.parent_id) AS "after!"
           FROM population_change_families f
           JOIN region_units rt1 ON rt1.id = f.rt_before
           LEFT JOIN region_units rw1 ON rw1.id = rt1.parent_id AND rw1.level = 'rw'
           JOIN region_units rt2 ON rt2.id = f.rt_after
           LEFT JOIN region_units rw2 ON rw2.id = rt2.parent_id AND rw2.level = 'rw'
           WHERE f.change_id = ANY($1) AND f.rt_before <> f.rt_after"#,
        changes
    )
    .fetch_all(conn)
    .await
    .context("reading which families the changes moved")?;
    let mut families: HashMap<Uuid, Vec<(FamilyId, Uuid, Uuid)>> = HashMap::new();
    for row in rows {
        let moved = (FamilyId(row.family_id), row.before, row.after);
        families.entry(row.change_id).or_default().push(moved);
    }
    Ok(families)
}

/// What is recorded about `concerned` now.
async fn people(
    conn: &mut PgConnection,
    concerned: &HashSet<ResidentId>,
) -> anyhow::Result<HashMap<ResidentId, Person>> {
    let ids: Vec<Uuid> = concerned.iter().map(|id| id.0).collect();
    sqlx::query!(
        "SELECT id, sex, citizenship, sex_corrected_on, citizenship_corrected_on
         FROM residents WHERE id = ANY($1)",
        &ids
    )
    .fetch_all(conn)
    .await
    .context("reading what is recorded about people")?
    .into_iter()
    .map(|row| {
        let person = Person {
            sex: sex(&row.sex)?,
            citizenship: citizenship(row.citizenship.as_deref())?,
            sex_corrected_on: row.sex_corrected_on,
            citizenship_corrected_on: row.citizenship_corrected_on,
        };
        Ok((ResidentId(row.id), person))
    })
    .collect()
}

/// The Hamlet of every Family now.
async fn family_hamlets(conn: &mut PgConnection) -> anyhow::Result<HashMap<FamilyId, Uuid>> {
    Ok(sqlx::query!(
        r#"SELECT f.id, COALESCE(rw.parent_id, rt.parent_id) AS "hamlet_id!"
           FROM families f
           JOIN region_units rt ON rt.id = f.rt_id
           LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'"#
    )
    .fetch_all(conn)
    .await
    .context("reading where the families are")?
    .into_iter()
    .map(|row| (FamilyId(row.id), row.hamlet_id))
    .collect())
}
