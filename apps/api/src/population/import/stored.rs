//! What is recorded already of the people in a file.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use sqlx::PgConnection;
use time::{Date, format_description::well_known::Iso8601};
use uuid::Uuid;

use super::{judge::Found, sheet::RawPerson, words::normalise};
use crate::{ApiError, population::numbers::Number16};

/// The head of a recorded Family.
struct StoredHead {
    nik: Option<String>,
    name: String,
    birth_date: Option<Date>,
}

/// A recorded Family, as far as one in a file is compared with it. Names are
/// normalised.
#[derive(Default)]
struct StoredFamily {
    card_number: Option<String>,
    head: Option<StoredHead>,
    names: Vec<String>,
}

/// What is recorded already of the people in a file.
pub(super) struct Stored {
    cards: HashSet<String>,
    /// The Family of each NIK.
    niks: HashMap<String, Uuid>,
    /// Those that have one of these NIKs or live in one of the file's RTs.
    families: HashMap<Uuid, StoredFamily>,
    /// The Families of each RT, by their head's name.
    heads: HashMap<(Uuid, String), Vec<Uuid>>,
    /// Everyone born on a day that the file names, by name and that day:
    /// whether each has a NIK.
    people: HashMap<(String, Date), Vec<bool>>,
    /// The birth date of every recorded head, by name.
    all_heads: HashMap<String, Vec<Option<Date>>>,
}

impl Stored {
    /// `rts` are those where the file has Families.
    pub(super) async fn read(
        conn: &mut PgConnection,
        people: &[RawPerson],
        rts: &[Uuid],
    ) -> Result<Self, ApiError> {
        let cards: Vec<String> = people
            .iter()
            .filter_map(|p| p.card_number.clone())
            .collect();
        let cards = sqlx::query_scalar!(
            r#"SELECT card_number AS "card_number!" FROM families WHERE card_number = ANY($1)"#,
            &cards
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for the card numbers")?;
        let niks: Vec<String> = people.iter().filter_map(|p| p.nik.clone()).collect();
        let niks: HashMap<String, Uuid> = sqlx::query!(
            r#"SELECT nik AS "nik!", family_id FROM residents WHERE nik = ANY($1)"#,
            &niks
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for the NIKs")?
        .into_iter()
        .map(|row| (row.nik, row.family_id))
        .collect();
        let with_niks: Vec<Uuid> = niks.values().copied().collect();
        let mut families: HashMap<Uuid, StoredFamily> = HashMap::new();
        let mut heads: HashMap<_, Vec<_>> = HashMap::new();
        for row in sqlx::query!(
            r#"SELECT f.id, f.rt_id, f.card_number, r.nik, r.name, r.birth_date,
                      r.relationship = 'head' AND r.state = 'active' AS "is_head!"
               FROM families f JOIN residents r ON r.family_id = f.id
               WHERE f.rt_id = ANY($1) OR f.id = ANY($2)"#,
            rts,
            &with_niks,
        )
        .fetch_all(&mut *conn)
        .await
        .context("reading the families")?
        {
            let family = families.entry(row.id).or_default();
            let name = normalise(&row.name);
            family.card_number = row.card_number;
            family.names.push(name.clone());
            if row.is_head {
                heads
                    .entry((row.rt_id, name.clone()))
                    .or_default()
                    .push(row.id);
                family.head = Some(StoredHead {
                    nik: row.nik,
                    name,
                    birth_date: row.birth_date,
                });
            }
        }
        for family in families.values_mut() {
            family.names.sort_unstable();
        }
        let born: Vec<Date> = people
            .iter()
            .filter_map(|p| Date::parse(p.birth_date.as_deref()?, &Iso8601::DATE).ok())
            .collect();
        let mut people: HashMap<_, Vec<_>> = HashMap::new();
        for row in sqlx::query!(
            r#"SELECT name, birth_date AS "birth_date!", nik IS NOT NULL AS "has_nik!"
               FROM residents WHERE birth_date = ANY($1)"#,
            &born
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for the birth dates")?
        {
            people
                .entry((normalise(&row.name), row.birth_date))
                .or_default()
                .push(row.has_nik);
        }
        let mut all_heads: HashMap<_, Vec<_>> = HashMap::new();
        for row in sqlx::query!(
            "SELECT name, birth_date FROM residents
             WHERE relationship = 'head' AND state = 'active'"
        )
        .fetch_all(conn)
        .await
        .context("looking for the heads")?
        {
            all_heads
                .entry(normalise(&row.name))
                .or_default()
                .push(row.birth_date);
        }
        Ok(Self {
            all_heads,
            people,
            cards: cards.into_iter().collect(),
            niks,
            families,
            heads,
        })
    }

    pub(super) fn has_nik(&self, nik: &str) -> bool {
        self.niks.contains_key(nik)
    }

    /// Whether a Family of the file is recorded already. Its card number says
    /// so, or its NIKs when nothing speaks against it. Without any usable
    /// number its head does.
    pub(super) fn holds(
        &self,
        card: Option<&Number16>,
        people: &[Found],
        rt: Option<Uuid>,
    ) -> bool {
        if card.is_some_and(|card| self.cards.contains(card.as_str())) {
            return true;
        }
        let mut niks = people.iter().filter_map(|person| person.nik.as_ref());
        match niks.next() {
            Some(first) => {
                let family = |nik: &Number16| self.niks.get(nik.as_str());
                family(first).is_some_and(|id| {
                    niks.all(|nik| family(nik) == Some(id))
                        && self
                            .families
                            .get(id)
                            .is_some_and(|stored| stored.is_that_of(card, people))
                })
            }
            None => card.is_none() && rt.is_some_and(|rt| self.holds_without_numbers(people, rt)),
        }
    }

    /// A head with the same name and birth date is the same. When nobody knows
    /// the birth date, everyone's name has to agree.
    fn holds_without_numbers(&self, people: &[Found], rt: Uuid) -> bool {
        let mut names: Vec<String> = people.iter().map(Found::name).collect();
        names.sort_unstable();
        people.iter().filter(|person| person.is_head()).any(|head| {
            self.namesakes(rt, head).any(|(family, stored)| {
                stored.birth_date == head.birth_date
                    && (head.birth_date.is_some() || family.names == names)
            })
        })
    }

    /// Whether this head of a Family without numbers may be recorded in any RT:
    /// the name is the same and no birth date says otherwise.
    pub(super) fn may_hold_anywhere(&self, head: &Found) -> bool {
        self.all_heads.get(&head.name()).is_some_and(|others| {
            others
                .iter()
                .any(|born| born.is_none() || head.birth_date.is_none() || *born == head.birth_date)
        })
    }

    /// Whether this head may be recorded in `rt`: the name is the same, no
    /// birth date says otherwise, and one of the two has no NIK to tell.
    pub(super) fn may_hold(&self, head: &Found, rt: Uuid) -> bool {
        self.namesakes(rt, head).any(|(_, stored)| {
            let same_day = match (stored.birth_date, head.birth_date) {
                (Some(stored), Some(born)) => stored == born,
                _ => true,
            };
            same_day && (stored.nik.is_none() || head.nik.is_none())
        })
    }

    /// Whether someone with this name and birth date is recorded anywhere,
    /// without a NIK on both sides to tell.
    pub(super) fn may_have(&self, person: &Found) -> bool {
        person
            .birth_date
            .and_then(|born| self.people.get(&(person.name(), born)))
            .is_some_and(|others| {
                others
                    .iter()
                    .any(|has_nik| !has_nik || person.nik.is_none())
            })
    }

    /// The Families in `rt` whose head has the name of `person`.
    fn namesakes(
        &self,
        rt: Uuid,
        person: &Found,
    ) -> impl Iterator<Item = (&StoredFamily, &StoredHead)> {
        self.heads
            .get(&(rt, person.name()))
            .into_iter()
            .flatten()
            .filter_map(|id| self.families.get(id))
            .filter_map(|family| Some((family, family.head.as_ref()?)))
    }
}

impl StoredFamily {
    /// Whether a Family of the file, whose NIKs are all in this one, is this
    /// one: it has the same head and no other card number.
    fn is_that_of(&self, card: Option<&Number16>, people: &[Found]) -> bool {
        let same_card = match (&self.card_number, card) {
            (Some(stored), Some(card)) => stored == card.as_str(),
            _ => true,
        };
        let same_head = self.head.as_ref().is_some_and(|stored| {
            people.iter().filter(|person| person.is_head()).any(|head| {
                match (&stored.nik, &head.nik) {
                    (Some(stored), Some(nik)) => stored == nik.as_str(),
                    _ => stored.name == head.name() && stored.birth_date == head.birth_date,
                }
            })
        });
        same_card && same_head
    }
}
