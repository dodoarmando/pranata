//! What a month tells in its books, and how it is stored once it is closed
//! (D-82): the figures and notes of the Monthly Recap (B.3) and the lines of the
//! Mutation Register (B.2).

use std::{collections::HashMap, ops::AddAssign};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    Balance, ChangeKind, CountedChange, Four, Month, MonthRecap, Row,
    notes::{Event, written},
};
use crate::{
    content::{iso_date, iso_date_opt},
    ids::ResidentId,
    population::{
        day, day_opt,
        lists::{Citizenship, Sex},
    },
};

/// The figures of a row of the recap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Counts {
    pub opening: Balance,
    pub born: Four,
    pub arrived: Four,
    pub died: Four,
    pub left: Four,
    pub closing: Balance,
}

/// One Hamlet in one month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HamletRow {
    pub id: Uuid,
    /// Without the Village's word for a Hamlet.
    pub name: String,
    pub counts: Counts,
    /// Everything beyond an ordinary event of the month, in words. They name no
    /// person.
    pub notes: Vec<String>,
}

/// All that both books tell of a month. `recap_months.recap` holds it, so that a
/// stored month is read without anything that can change later: it has the
/// Hamlets by name and in their order, and the names of the people that the
/// Mutation Register lists, which cannot be printed without them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonthContent {
    pub rows: Vec<HamletRow>,
    pub total: Counts,
    /// The lines of the Mutation Register, in their order.
    pub mutations: Vec<Mutation>,
}

/// Someone whom a month counted as coming into the Village or going out of it. A
/// void of what an earlier month counted is the opposite of what it takes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mutation {
    pub resident: ResidentId,
    pub name: String,
    pub birth_place: Option<String>,
    #[serde(serialize_with = "iso_date_opt", deserialize_with = "day_opt")]
    pub birth_date: Option<Date>,
    /// As they were counted, like `citizenship`, which can differ from what is
    /// recorded now.
    pub sex: Sex,
    pub citizenship: Citizenship,
    /// The column of the recap that counts them.
    pub way: Way,
    /// Where from, where to or where they died, when it is known; "Lahir" for a
    /// birth, and "-" for a void, which has none.
    pub place: Option<String>,
    /// When it happened, or when it was voided.
    #[serde(serialize_with = "iso_date", deserialize_with = "day")]
    pub on: Date,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    Born,
    Arrived,
    Died,
    Left,
}

impl AddAssign for Four {
    fn add_assign(&mut self, other: Self) {
        self.wna_l += other.wna_l;
        self.wna_p += other.wna_p;
        self.wni_l += other.wni_l;
        self.wni_p += other.wni_p;
    }
}

impl AddAssign for Balance {
    fn add_assign(&mut self, other: Self) {
        self.people += other.people;
        self.families += other.families;
    }
}

impl AddAssign for Counts {
    fn add_assign(&mut self, other: Self) {
        self.opening += other.opening;
        self.born += other.born;
        self.arrived += other.arrived;
        self.died += other.died;
        self.left += other.left;
        self.closing += other.closing;
    }
}

impl From<&Row> for Counts {
    fn from(row: &Row) -> Self {
        Self {
            opening: row.opening,
            born: row.born,
            arrived: row.arrived,
            died: row.died,
            left: row.left,
            closing: row.closing,
        }
    }
}

pub(in crate::population) fn total(rows: impl IntoIterator<Item = Counts>) -> Counts {
    let mut total = Counts::default();
    for row in rows {
        total += row;
    }
    total
}

pub(in crate::population) async fn stored_content(
    conn: &mut PgConnection,
    month: Month,
) -> anyhow::Result<MonthContent> {
    let recap = sqlx::query_scalar!(
        "SELECT recap FROM recap_months WHERE month = $1",
        month.first_day()
    )
    .fetch_one(conn)
    .await
    .context("reading a stored month")?
    .context("a month was stored without its recap")?;
    serde_json::from_value(recap).context("reading a stored recap")
}

/// What the books tell of a computed month, with the Hamlets and people as they
/// are called now.
///
/// # Errors
/// Fails when a query fails.
pub async fn content(conn: &mut PgConnection, recap: &MonthRecap) -> anyhow::Result<MonthContent> {
    let rows = hamlet_rows(conn, recap).await?;
    Ok(MonthContent {
        total: total(rows.iter().map(|row| row.counts)),
        mutations: mutations(conn, recap).await?,
        rows,
    })
}

/// A row for each Hamlet that is in use or that the month counts something in.
async fn hamlet_rows(
    conn: &mut PgConnection,
    recap: &MonthRecap,
) -> anyhow::Result<Vec<HamletRow>> {
    let hamlets = sqlx::query!(
        r#"SELECT h.id, h.name AS "name!", h.is_active, v.hamlet_term
           FROM region_units h JOIN village v ON v.id = 1
           WHERE h.level = 'hamlet' ORDER BY h.position, h.id"#
    )
    .fetch_all(conn)
    .await
    .context("reading the hamlets")?;
    // Notes name a Hamlet with the Village's word for it.
    let called: HashMap<Uuid, String> = hamlets
        .iter()
        .map(|hamlet| (hamlet.id, format!("{} {}", hamlet.hamlet_term, hamlet.name)))
        .collect();
    Ok(hamlets
        .into_iter()
        .filter_map(|hamlet| {
            let row = recap.rows.get(&hamlet.id);
            if row.is_none() && !hamlet.is_active {
                return None;
            }
            let notes = row.into_iter().flat_map(|row| &row.notes);
            Some(HamletRow {
                id: hamlet.id,
                name: hamlet.name,
                counts: row.map_or_default(Counts::from),
                notes: notes
                    .map(|note| note.text(|id| called.get(&id).map_or("", String::as_str)))
                    .collect(),
            })
        })
        .collect())
}

/// What a line of the Mutation Register says about a change.
struct ChangeRow {
    kind: ChangeKind,
    happened_on: Date,
    place: Option<String>,
    record_correction: bool,
    /// The Village's date then.
    voided_on: Option<Date>,
}

/// What a line of the Mutation Register says about a person.
struct PersonRow {
    /// Members of a Family follow each other as on their card.
    rank: usize,
    name: String,
    birth_place: Option<String>,
    birth_date: Option<Date>,
}

/// A line for everyone who came into the Village or went out of it, in the order
/// of the changes. Whoever only changed Family or Hamlet has none.
async fn mutations(conn: &mut PgConnection, recap: &MonthRecap) -> anyhow::Result<Vec<Mutation>> {
    let changes = changes(conn, recap).await?;
    let people = people(conn, recap).await?;
    let mut mutations = Vec::new();
    for counted in &recap.changes {
        let change = changes
            .get(&counted.id.0)
            .context("a counted change is not recorded")?;
        let mut lines = Vec::new();
        for movement in &counted.movements {
            let (person, enters) = match (movement.before, movement.after) {
                (None, Some(person)) => (person, true),
                (Some(person), None) => (person, false),
                _ => continue,
            };
            let row = people
                .get(&movement.resident)
                .context("a counted person is not recorded")?;
            let (way, place, on, notes) = told(counted, change, recap.month, enters);
            let mutation = Mutation {
                resident: movement.resident,
                name: row.name.clone(),
                birth_place: row.birth_place.clone(),
                birth_date: row.birth_date,
                sex: person.sex,
                citizenship: person.citizenship,
                way,
                place,
                on,
                notes,
            };
            lines.push((row.rank, mutation));
        }
        lines.sort_by_key(|(rank, _)| *rank);
        mutations.extend(lines.into_iter().map(|(_, line)| line));
    }
    Ok(mutations)
}

/// What a line tells of the change itself: the column, the place, the date and
/// the notes.
fn told(
    counted: &CountedChange,
    change: &ChangeRow,
    month: Month,
    enters: bool,
) -> (Way, Option<String>, Date, Vec<String>) {
    let happened_on = change.happened_on;
    if counted.void {
        let way = if enters { Way::Arrived } else { Way::Left };
        let voided = Event::of(change.kind, !enters).word();
        let note = format!("Pembatalan {voided} tanggal {}", written(happened_on));
        let on = change.voided_on.unwrap_or(happened_on);
        return (way, Some("-".to_owned()), on, vec![note]);
    }
    let place = change.place.clone();
    let (way, place) = match Event::of(change.kind, enters) {
        // The form has no column for births, so they stand among those who came.
        Event::Birth => (Way::Born, Some("Lahir".to_owned())),
        Event::Arrival => (Way::Arrived, place),
        Event::Death => (Way::Died, place),
        Event::Departure => (Way::Left, place),
    };
    let mut notes = Vec::new();
    if Month::of(happened_on) < month {
        notes.push("Baru dicatat".to_owned());
    }
    if change.record_correction {
        notes.push("Koreksi pencatatan".to_owned());
    }
    (way, place, happened_on, notes)
}

async fn changes(
    conn: &mut PgConnection,
    recap: &MonthRecap,
) -> anyhow::Result<HashMap<Uuid, ChangeRow>> {
    let ids: Vec<Uuid> = recap.changes.iter().map(|change| change.id.0).collect();
    sqlx::query!(
        r#"SELECT c.id, c.kind, c.happened_on, c.place, c.record_correction,
                  (c.voided_at AT TIME ZONE v.time_zone)::date AS voided_on
           FROM population_changes c JOIN village v ON v.id = 1
           WHERE c.id = ANY($1)"#,
        &ids
    )
    .fetch_all(conn)
    .await
    .context("reading the changes of a month")?
    .into_iter()
    .map(|row| {
        let change = ChangeRow {
            kind: ChangeKind::from_db(&row.kind)?,
            happened_on: row.happened_on,
            place: row.place,
            record_correction: row.record_correction,
            voided_on: row.voided_on,
        };
        Ok((row.id, change))
    })
    .collect()
}

/// Also someone whose entry was voided: the line that takes back what an earlier
/// month counted is the one place that still tells of them.
async fn people(
    conn: &mut PgConnection,
    recap: &MonthRecap,
) -> anyhow::Result<HashMap<ResidentId, PersonRow>> {
    let ids: Vec<Uuid> = recap
        .changes
        .iter()
        .flat_map(|change| &change.movements)
        .map(|movement| movement.resident.0)
        .collect();
    let rows = sqlx::query!(
        "SELECT id, name, birth_place, birth_date FROM residents
         WHERE id = ANY($1) ORDER BY family_id, position, id",
        &ids
    )
    .fetch_all(conn)
    .await
    .context("reading the people of a month")?;
    Ok(rows
        .into_iter()
        .enumerate()
        .map(|(rank, row)| {
            let person = PersonRow {
                rank,
                name: row.name,
                birth_place: row.birth_place,
                birth_date: row.birth_date,
            };
            (ResidentId(row.id), person)
        })
        .collect())
}
