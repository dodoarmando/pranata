//! How recorded changes are read again.

use std::collections::{BTreeSet, HashMap};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::Standing;
use crate::{
    ApiError,
    content::iso_date,
    ids::{ChangeId, FamilyId, ResidentId},
    population::{
        FamilyRef, Place, day,
        families::{refs, snapshot},
        places,
        recap::{ChangeKind, Month},
        search::on_page,
    },
    writes::invalid,
};

/// A dated change with everyone and every Family it concerns. No number is in
/// it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChangeDetail {
    pub id: ChangeId,
    pub kind: ChangeKind,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub happened_on: Date,
    /// Where someone died, came from or went to.
    pub place: Option<String>,
    pub record_correction: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub recorded_at: OffsetDateTime,
    /// Also those who stayed and only got another relationship, and in a move
    /// everyone who lived in the Families when it was recorded.
    pub people: Vec<ChangedPerson>,
    /// Every Family someone was in before or after it.
    pub families: Vec<ChangedFamily>,
    /// `null` while the change stands.
    pub voided: Option<ChangeVoid>,
}

/// That a change was wrong. What it did is put back, and it stays recorded.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChangeVoid {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    pub reason: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangedPerson {
    pub id: ResidentId,
    /// As it is recorded now.
    pub name: String,
    /// `null` for someone who was never recorded before.
    pub before: Option<Standing>,
    pub after: Standing,
    /// The change that first recorded them was voided. Only their changes still
    /// tell of them; every other operation answers as if they were not recorded.
    pub entry_voided: bool,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ChangedFamily {
    /// As it is now.
    pub family: FamilyRef,
    /// It came into being with this change.
    pub created: bool,
    /// Where it was; `null` when it was created or stayed where it is.
    pub place_before: Option<Place>,
    /// Where it came; `null` when it stayed where it is.
    pub place_after: Option<Place>,
}

/// Which changes to find. What is left out asks for nothing, and everything
/// else has to be true at once.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ChangeFilter {
    pub kind: Option<ChangeKind>,
    /// The month it happened in, by its first day, whichever month counts it.
    #[serde(deserialize_with = "day_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub month: Option<Date>,
    /// It did something to them.
    pub resident_id: Option<ResidentId>,
    /// Someone was in it before or after, or it moved.
    pub family_id: Option<FamilyId>,
}

/// A filter and the page of its answer, from 1.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeSearch {
    pub filter: ChangeFilter,
    #[schema(minimum = 1)]
    pub page: Option<usize>,
}

/// 50 changes a page, the latest date first.
#[derive(Debug, Serialize, ToSchema)]
pub struct ChangePage {
    /// On all pages.
    pub total: usize,
    pub changes: Vec<ChangeDetail>,
}

fn day_opt<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Date>, D::Error> {
    #[derive(Deserialize)]
    struct Day(#[serde(deserialize_with = "day")] Date);
    Ok(Option::<Day>::deserialize(deserializer)?.map(|Day(date)| date))
}

/// One change.
///
/// # Errors
/// 404 `change_not_found`.
pub async fn get(db: &PgPool, id: ChangeId) -> Result<ChangeDetail, ApiError> {
    let mut tx = snapshot(db).await?;
    detail(&mut tx, id).await
}

/// The changes that match a filter, the latest date first.
///
/// # Errors
/// 422 `validation_failed` (`month` or `page`, `invalid`).
pub async fn search(db: &PgPool, search: &ChangeSearch) -> Result<ChangePage, ApiError> {
    let ChangeFilter {
        kind,
        month,
        resident_id,
        family_id,
    } = &search.filter;
    if month.is_some_and(|month| month.day() != 1) {
        return Err(ApiError::Validation(vec![invalid("month", "invalid")]));
    }
    let mut tx = snapshot(db).await?;
    let found = sqlx::query_scalar!(
        "SELECT c.id FROM population_changes c
         WHERE ($1::text IS NULL OR c.kind = $1)
           AND ($2::date IS NULL OR c.happened_on BETWEEN $2 AND $3)
           AND ($4::uuid IS NULL OR EXISTS (
               SELECT 1 FROM population_change_residents r
               WHERE r.change_id = c.id AND r.resident_id = $4))
           AND ($5::uuid IS NULL OR EXISTS (
               SELECT 1 FROM population_change_residents r
               WHERE r.change_id = c.id AND $5 IN (r.family_before, r.family_after)
           ) OR EXISTS (
               SELECT 1 FROM population_change_families f
               WHERE f.change_id = c.id AND f.family_id = $5))
         ORDER BY c.happened_on DESC, c.seq DESC",
        kind.map(ChangeKind::as_str),
        *month,
        month.map(|month| Month::of(month).last_day()),
        resident_id.map(|id| id.0),
        family_id.map(|id| id.0),
    )
    .fetch_all(&mut *tx)
    .await
    .context("searching the changes")?;
    Ok(ChangePage {
        total: found.len(),
        changes: details(&mut tx, on_page(&found, search.page)?).await?,
    })
}

pub(super) async fn detail(
    conn: &mut PgConnection,
    id: ChangeId,
) -> Result<ChangeDetail, ApiError> {
    let found = details(conn, &[id.0]).await?.pop();
    found.ok_or(ApiError::NotFound("change_not_found"))
}

/// `changes` as the screens show them, in the order given.
async fn details(conn: &mut PgConnection, changes: &[Uuid]) -> anyhow::Result<Vec<ChangeDetail>> {
    let rows = sqlx::query!(
        "SELECT id, kind, happened_on, place, record_correction, recorded_at, voided_at,
                void_reason
         FROM population_changes WHERE id = ANY($1) ORDER BY array_position($1, id)",
        changes
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the changes")?;
    let mut people = changed_people(conn, changes).await?;
    let mut families = changed_families(conn, changes, &people).await?;
    rows.into_iter()
        .map(|row| {
            Ok(ChangeDetail {
                id: ChangeId(row.id),
                kind: ChangeKind::from_db(&row.kind)?,
                happened_on: row.happened_on,
                place: row.place,
                record_correction: row.record_correction,
                recorded_at: row.recorded_at,
                people: people.remove(&row.id).unwrap_or_default(),
                families: families.remove(&row.id).unwrap_or_default(),
                voided: row
                    .voided_at
                    .zip(row.void_reason)
                    .map(|(at, reason)| ChangeVoid { at, reason }),
            })
        })
        .collect()
}

/// Everyone each of `changes` concerns, in the order of their cards.
async fn changed_people(
    conn: &mut PgConnection,
    changes: &[Uuid],
) -> anyhow::Result<HashMap<Uuid, Vec<ChangedPerson>>> {
    let rows = sqlx::query!(
        "SELECT c.change_id, c.resident_id, r.name, r.entry_voided, c.family_before, c.family_after,
                c.state_before, c.state_after, c.relationship_before, c.relationship_after
         FROM population_change_residents c
         JOIN residents r ON r.id = c.resident_id
         WHERE c.change_id = ANY($1)
         ORDER BY c.change_id, r.family_id, r.position, r.id",
        changes
    )
    .fetch_all(conn)
    .await
    .context("reading whom the changes concern")?;
    let mut people: HashMap<Uuid, Vec<ChangedPerson>> = HashMap::new();
    for row in rows {
        let before = Standing::before(
            row.family_before,
            row.state_before.as_deref(),
            row.relationship_before.as_deref(),
        )?;
        people
            .entry(row.change_id)
            .or_default()
            .push(ChangedPerson {
                id: ResidentId(row.resident_id),
                name: row.name,
                before,
                after: Standing::from_db(
                    row.family_after,
                    &row.state_after,
                    &row.relationship_after,
                )?,
                entry_voided: row.entry_voided,
            });
    }
    Ok(people)
}

/// Every Family each of `changes` concerns: those of its `people`, and those it
/// created or moved.
async fn changed_families(
    conn: &mut PgConnection,
    changes: &[Uuid],
    people: &HashMap<Uuid, Vec<ChangedPerson>>,
) -> anyhow::Result<HashMap<Uuid, Vec<ChangedFamily>>> {
    let rows = sqlx::query!(
        "SELECT change_id, family_id, rt_before, rt_after, created
         FROM population_change_families WHERE change_id = ANY($1)",
        changes
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading which families the changes created or moved")?;
    let rts: Vec<Uuid> = rows
        .iter()
        .flat_map(|row| row.rt_before.into_iter().chain([row.rt_after]))
        .collect();
    let places = places(conn, &rts).await?;
    let mut concerned: HashMap<Uuid, BTreeSet<Uuid>> = HashMap::new();
    for row in &rows {
        concerned
            .entry(row.change_id)
            .or_default()
            .insert(row.family_id);
    }
    for (change, people) in people {
        let standings = people
            .iter()
            .flat_map(|p| p.before.into_iter().chain([p.after]));
        concerned
            .entry(*change)
            .or_default()
            .extend(standings.map(|standing| standing.family.0));
    }
    let ids: BTreeSet<Uuid> = concerned.values().flatten().copied().collect();
    let ids: Vec<FamilyId> = ids.into_iter().map(FamilyId).collect();
    let refs = refs(conn, &ids).await?;

    let mut families = HashMap::new();
    for (change, ids) in concerned {
        let concerned = ids.into_iter().map(|id| {
            let row = rows
                .iter()
                .find(|row| (row.change_id, row.family_id) == (change, id));
            let moved = row.filter(|row| row.rt_before != Some(row.rt_after));
            let place = |rt: Option<Uuid>| rt.and_then(|rt| places.get(&rt).cloned());
            Ok(ChangedFamily {
                family: refs
                    .get(&id)
                    .cloned()
                    .context("a change without its Family")?,
                created: row.is_some_and(|row| row.created),
                place_before: place(moved.and_then(|row| row.rt_before)),
                place_after: place(moved.map(|row| row.rt_after)),
            })
        });
        families.insert(change, concerned.collect::<anyhow::Result<_>>()?);
    }
    Ok(families)
}
