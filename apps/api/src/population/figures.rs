//! The public figures (D-89) as raw counts. They are stored with the Baseline
//! and with every month that is closed; whoever shows them folds the small
//! ones first.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Context;
use serde::Serialize;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::{Counted, lists::Sex};
use crate::{
    content::iso_date,
    ids::{FamilyId, ResidentId},
};

/// How many live in one Hamlet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HamletFigure {
    pub id: Uuid,
    /// As it was called then.
    pub name: String,
    pub people: i64,
    pub families: i64,
}

/// What is known about a group of people. No figure crosses two properties.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Figures {
    /// The day they hold for, on which ages are taken.
    #[serde(serialize_with = "iso_date")]
    pub as_of: Date,
    pub people: i64,
    /// Those with someone in them.
    pub families: i64,
    pub male: i64,
    pub female: i64,
    /// Those where someone lives, in the Village's order.
    pub hamlets: Vec<HamletFigure>,
    /// 0 to 4, 5 to 14, 15 to 24, 25 to 59, and 60 or older. Who has no birth
    /// date is in none.
    pub ages: [i64; 5],
    /// By the stored word. Whose education is not known is left out.
    pub education: BTreeMap<String, i64>,
    /// By number, otherwise as `education`.
    pub occupation: BTreeMap<String, i64>,
}

/// The place in [`Figures::ages`] of an age in full years.
const fn band(age: i32) -> usize {
    match age {
        ..=4 => 0,
        5..=14 => 1,
        15..=24 => 2,
        25..=59 => 3,
        _ => 4,
    }
}

/// Count `people`. Where they live and their sex come from what is counted;
/// birth date, education and occupation from what is recorded now.
///
/// # Errors
/// Fails when a query fails.
pub async fn figures(
    conn: &mut PgConnection,
    people: &BTreeMap<ResidentId, Counted>,
    as_of: Date,
) -> anyhow::Result<Figures> {
    let mut figures = Figures {
        as_of,
        people: 0,
        families: 0,
        male: 0,
        female: 0,
        hamlets: Vec::new(),
        ages: [0; 5],
        education: BTreeMap::new(),
        occupation: BTreeMap::new(),
    };
    let mut families: HashSet<FamilyId> = HashSet::new();
    let mut hamlets: HashMap<Uuid, (i64, i64)> = HashMap::new();
    for person in people.values() {
        figures.people += 1;
        match person.sex {
            Sex::Male => figures.male += 1,
            Sex::Female => figures.female += 1,
        }
        let hamlet = hamlets.entry(person.hamlet).or_default();
        hamlet.0 += 1;
        // A Family is in one Hamlet.
        if families.insert(person.family) {
            figures.families += 1;
            hamlet.1 += 1;
        }
    }

    let ids: Vec<Uuid> = hamlets.keys().copied().collect();
    figures.hamlets = sqlx::query!(
        r#"SELECT id, name AS "name!" FROM region_units WHERE id = ANY($1) ORDER BY position, id"#,
        &ids
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the hamlets of the figures")?
    .into_iter()
    .map(|row| {
        let (people, families) = hamlets.get(&row.id).copied().unwrap_or_default();
        HamletFigure {
            id: row.id,
            name: row.name,
            people,
            families,
        }
    })
    .collect();

    let ids: Vec<Uuid> = people.keys().map(|id| id.0).collect();
    let rows = sqlx::query!(
        "SELECT date_part('year', age($2::date::timestamp, birth_date::timestamp))::int AS age,
                education, occupation
         FROM residents WHERE id = ANY($1)",
        &ids,
        as_of,
    )
    .fetch_all(conn)
    .await
    .context("reading the people of the figures")?;
    for row in rows {
        if let Some(age) = row.age {
            figures.ages[band(age)] += 1;
        }
        if let Some(education) = row.education {
            *figures.education.entry(education).or_default() += 1;
        }
        if let Some(occupation) = row.occupation {
            *figures
                .occupation
                .entry(occupation.to_string())
                .or_default() += 1;
        }
    }
    Ok(figures)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_band_begins_where_the_one_before_ends() {
        let ages = [0, 4, 5, 14, 15, 24, 25, 59, 60, 101];
        assert_eq!(ages.map(band), [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
    }
}
