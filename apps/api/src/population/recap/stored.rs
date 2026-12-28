//! What a month tells in its books, and how it is stored once it is closed
//! (D-82): the figures and notes of the Monthly Recap (B.3) and the lines of the
//! Mutation Register (B.2).
//!
//! A Sent month is never written again, so every later release must read what
//! this one stored. [`MonthContent`] and all that is in it only ever gain fields,
//! each with a `#[serde(default)]`; none is renamed, removed or given another
//! meaning, and no word of an enum either. What can be empty may be left out. A
//! figure may not, because a zero that nobody counted would be printed as one.

use std::{
    collections::{BTreeMap, HashMap},
    ops::AddAssign,
};

use anyhow::Context;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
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
        Counted, day, day_opt,
        lists::{Citizenship, Sex},
    },
};

/// The figures of a row of the recap.
///
/// Closed months are stored with it, so a field is only ever added, with a
/// default, and never renamed.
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
///
/// Closed months are stored with it, so a field is only ever added, with a
/// default, and never renamed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct HamletRow {
    pub id: Uuid,
    /// Without the Village's word for a Hamlet.
    pub name: String,
    pub counts: Counts,
    /// Everything beyond an ordinary event of the month, in words. They name no
    /// person.
    #[serde(default)]
    #[schema(required = true)]
    pub notes: Vec<String>,
}

/// All that both books tell of a month. `recap_months.recap` holds it, so that a
/// stored month is read without anything that can change later: it has the
/// Hamlets by name and in their order, and the names of the people that the
/// Mutation Register lists, which cannot be printed without them. Fields are only
/// ever added to it, with a default, and never renamed.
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
    #[serde(default)]
    pub birth_place: Option<String>,
    #[serde(default, serialize_with = "iso_date_opt", deserialize_with = "day_opt")]
    pub birth_date: Option<Date>,
    /// As they were counted, like `citizenship`, which can differ from what is
    /// recorded now.
    pub sex: Sex,
    pub citizenship: Citizenship,
    /// The column of the recap that counts them.
    pub way: Way,
    /// Where from, where to or where they died, when it is known; "Lahir" for a
    /// birth, and "-" for a void, which has none.
    #[serde(default)]
    pub place: Option<String>,
    /// When it happened, or when it was voided.
    #[serde(serialize_with = "iso_date", deserialize_with = "day")]
    pub on: Date,
    #[serde(default)]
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
    from_stored(month, recap)
}

/// Read what is stored of the recap of `month`, or a part of it. A complaint of
/// serde quotes the value, which can be the name of a Resident, so an error tells
/// only its kind (D-70).
pub(in crate::population) fn from_stored<T: DeserializeOwned>(
    month: Month,
    stored: Value,
) -> anyhow::Result<T> {
    serde_json::from_value(stored).map_err(|error| {
        let kind = error.classify();
        anyhow::anyhow!("the stored recap of {month} cannot be read: {kind:?}")
    })
}

/// Store who is there at the end of the month that begins on `month`. The next
/// one opens with them.
pub(in crate::population) async fn store_people(
    conn: &mut PgConnection,
    month: Date,
    people: &BTreeMap<ResidentId, Counted>,
) -> anyhow::Result<()> {
    let residents: Vec<Uuid> = people.keys().map(|id| id.0).collect();
    let families: Vec<Uuid> = people.values().map(|person| person.family.0).collect();
    let hamlets: Vec<Uuid> = people.values().map(|person| person.hamlet).collect();
    let sexes: Vec<&str> = people.values().map(|person| person.sex.as_str()).collect();
    let citizenships: Vec<&str> = people
        .values()
        .map(|person| person.citizenship.as_str())
        .collect();
    sqlx::query!(
        "INSERT INTO recap_people (month, resident_id, family_id, hamlet_id, sex, citizenship)
         SELECT $1, * FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::text[], $6::text[])",
        month,
        &residents,
        &families,
        &hamlets,
        &sexes as &[&str],
        &citizenships as &[&str],
    )
    .execute(conn)
    .await
    .context("storing the people of a month")?;
    Ok(())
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
        let on = change.voided_on.unwrap_or(happened_on);
        // That day can lie after the month, which is closed only later.
        let note = format!(
            "Pembatalan {voided} tanggal {}, dibatalkan tanggal {}",
            written(happened_on),
            written(on)
        );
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

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::date;

    use super::*;

    /// A stored month as the first release that stores them writes it. Those that
    /// were Sent keep this shape for good, so the file is never edited: when a
    /// field is added, a second sample beside it has the field, and both are read.
    const SAMPLE: &str = include_str!("stored-month.json");

    /// What [`SAMPLE`] holds. Every way, sex and citizenship is in it.
    fn sample() -> MonthContent {
        let four = |wna_l, wna_p, wni_l, wni_p| Four {
            wna_l,
            wna_p,
            wni_l,
            wni_p,
        };
        let balance = |people, families| Balance { people, families };
        let mawar = Counts {
            opening: balance(four(1, 2, 13, 14), 9),
            born: four(0, 0, 1, 0),
            arrived: four(0, 1, 0, 0),
            died: four(1, 0, 0, 0),
            left: four(0, 0, 0, 1),
            closing: balance(four(0, 3, 14, 13), 10),
        };
        let melati = Counts::default();
        let line = |id, name: &str, way, on| Mutation {
            resident: ResidentId(Uuid::from_u128(id)),
            name: name.to_owned(),
            birth_place: None,
            birth_date: None,
            sex: Sex::Male,
            citizenship: Citizenship::Wni,
            way,
            place: None,
            on,
            notes: Vec::new(),
        };
        MonthContent {
            rows: vec![
                HamletRow {
                    id: Uuid::from_u128(1),
                    name: "Mawar".to_owned(),
                    counts: mawar,
                    notes: vec!["1 kelahiran tanggal 28-11-2026 baru dicatat".to_owned()],
                },
                HamletRow {
                    id: Uuid::from_u128(2),
                    name: "Melati".to_owned(),
                    counts: melati,
                    notes: Vec::new(),
                },
            ],
            total: mawar,
            mutations: vec![
                Mutation {
                    birth_place: Some("Desa Contoh".to_owned()),
                    birth_date: Some(date!(2026 - 11 - 28)),
                    place: Some("Lahir".to_owned()),
                    notes: vec!["Baru dicatat".to_owned()],
                    ..line(11, "Bayu Contoh", Way::Born, date!(2026 - 11 - 28))
                },
                Mutation {
                    sex: Sex::Female,
                    citizenship: Citizenship::Wna,
                    birth_date: Some(date!(1990 - 08 - 17)),
                    place: Some("Siak".to_owned()),
                    ..line(12, "Hana Misal", Way::Arrived, date!(2026 - 12 - 03))
                },
                Mutation {
                    citizenship: Citizenship::Wna,
                    ..line(13, "Joko Umpama", Way::Died, date!(2026 - 12 - 10))
                },
                Mutation {
                    sex: Sex::Female,
                    place: Some("Pekanbaru".to_owned()),
                    ..line(14, "Tini Teladan", Way::Left, date!(2026 - 12 - 12))
                },
            ],
        }
    }

    #[test]
    fn a_stored_month_is_read_by_every_later_release() {
        let read: MonthContent = serde_json::from_str(SAMPLE).unwrap();
        assert_eq!(read, sample());
    }

    #[test]
    fn a_month_is_stored_exactly_so() {
        let stored: Value = serde_json::from_str(SAMPLE).unwrap();
        assert_eq!(serde_json::to_value(sample()).unwrap(), stored);
    }

    /// Whatever can be empty may also be left out. A figure may not: a zero that
    /// nobody counted would be printed as one.
    #[test]
    fn only_what_can_be_empty_may_be_left_out() {
        let mut stored: Value = serde_json::from_str(SAMPLE).unwrap();
        let drop = |object: &mut Value, field: &str| {
            object.as_object_mut().unwrap().remove(field).unwrap();
        };
        // Joko Umpama has none of them, and neither has Melati.
        for field in ["birth_place", "birth_date", "place", "notes"] {
            drop(&mut stored["mutations"][2], field);
        }
        drop(&mut stored["rows"][1], "notes");
        let read: MonthContent = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(read, sample());

        for (pointer, field) in [
            ("", "total"),
            ("", "mutations"),
            ("/total/born", "wni_l"),
            ("/total/closing", "families"),
            ("/rows/0", "counts"),
            ("/mutations/0", "name"),
        ] {
            let mut stored = stored.clone();
            drop(stored.pointer_mut(pointer).unwrap(), field);
            let read = serde_json::from_value::<MonthContent>(stored);
            assert!(read.is_err(), "{field} was left out");
        }
        // One that a later release adds is no hindrance.
        stored["added_later"] = json!(1);
        assert!(serde_json::from_value::<MonthContent>(stored).is_ok());
    }
}
