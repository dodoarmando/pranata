//! Who belongs together in a file, and who stands in it twice.

use std::{
    collections::{HashMap, HashSet},
    hash::Hash,
};

use super::{
    region::{region_number, said},
    sheet::RawPerson,
    words::normalise,
};
use crate::population::numbers::Number16;

/// The rows of one Family.
#[derive(Default)]
pub(super) struct Group<'a> {
    /// As the file has them.
    pub(super) rows: Vec<&'a RawPerson>,
    /// Every person once.
    pub(super) people: Vec<&'a RawPerson>,
    /// The other rows of someone in `people`.
    pub(super) repeated: Vec<&'a RawPerson>,
}

/// Whether a NIK or family card number only stands in for one that is not
/// known, such as those `OpenSID` makes up: no province's code starts with 0.
pub(super) fn is_temporary(number: &str) -> bool {
    number.starts_with('0')
}

/// A NIK with 16 digits that may be someone's.
fn whole_nik(person: &RawPerson) -> Option<&str> {
    person
        .nik
        .as_deref()
        .filter(|nik| !is_temporary(nik) && Number16::parse(nik).is_some())
}

/// A row's family card number. A cell without a digit, such as "BELUM ADA",
/// holds none.
pub(super) fn card_of(person: &RawPerson) -> Option<&str> {
    person
        .card_number
        .as_deref()
        .filter(|card| card.chars().any(|c| c.is_ascii_digit()))
}

/// The name as names are compared; empty when the row has none.
fn name_of(person: &RawPerson) -> String {
    normalise(person.name.as_deref().unwrap_or_default())
}

/// The people of each Family, in the order of the file: those with the same
/// family card number as it is written, also a temporary one, or without one,
/// neighbours with the same head, RW and RT. Where the layout does not name the
/// head, a row without a card number is a Family of its own. `relationship`
/// says what a row's relationship means.
pub(super) fn groups(
    people: &[RawPerson],
    relationship: impl Fn(&RawPerson) -> String,
) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = Vec::new();
    let mut by_card: HashMap<&str, usize> = HashMap::new();
    let mut before: Option<&RawPerson> = None;
    for person in people {
        let place = |person: &RawPerson| {
            [&person.place.rw, &person.place.rt].map(|number| region_number(number.as_deref()))
        };
        let group = match (card_of(person), before) {
            (Some(card), _) => by_card.get(card).copied(),
            (None, Some(last))
                if person.head_name.is_some()
                    && card_of(last).is_none()
                    && last.head_name == person.head_name
                    && place(last) == place(person) =>
            {
                groups.len().checked_sub(1)
            }
            _ => None,
        };
        let group = group.unwrap_or_else(|| {
            groups.push(Group::default());
            groups.len() - 1
        });
        if let Some(card) = card_of(person) {
            by_card.insert(card, group);
        }
        groups[group].rows.push(person);
        before = Some(person);
    }
    for group in &mut groups {
        group.tell_people_apart(&relationship);
    }
    groups
}

impl Group<'_> {
    /// Rows with the same name, birth date and relationship are one person,
    /// unless their NIKs differ. The row that has a NIK is the one to keep.
    fn tell_people_apart(&mut self, relationship: impl Fn(&RawPerson) -> String) {
        let mut seen: HashMap<_, Vec<usize>> = HashMap::new();
        for &row in &self.rows {
            let name = name_of(row);
            if name.is_empty() {
                self.people.push(row);
                continue;
            }
            let born = said(row.birth_date.as_deref());
            let same = seen.entry((name, born, relationship(row))).or_default();
            let kept = same.iter().copied().find(|&at| {
                let (kept, this) = (whole_nik(self.people[at]), whole_nik(row));
                kept.is_none() || this.is_none() || kept == this
            });
            let Some(kept) = kept else {
                same.push(self.people.len());
                self.people.push(row);
                continue;
            };
            let mut other = row;
            if whole_nik(self.people[kept]).is_none() && whole_nik(row).is_some() {
                std::mem::swap(&mut self.people[kept], &mut other);
            }
            self.repeated.push(other);
        }
    }
}

/// The numbers of a whole file, which tell when one stands in it twice.
pub(super) struct Numbers<'a> {
    cards: HashSet<&'a str>,
    /// The names of everyone who has a NIK.
    niks: HashMap<&'a str, Vec<String>>,
}

/// How often a NIK stands in the file.
pub(super) enum Holders {
    One,
    /// The same person again, in another Family or in another way.
    SamePerson,
    /// Someone else has it too, and the file does not say whose it is.
    Others,
}

impl<'a> Numbers<'a> {
    pub(super) fn of(groups: &[Group<'a>]) -> Self {
        let people = || groups.iter().flat_map(|group| group.people.iter().copied());
        let mut niks: HashMap<&str, Vec<String>> = HashMap::new();
        for person in people() {
            if let Some(nik) = whole_nik(person) {
                niks.entry(nik).or_default().push(name_of(person));
            }
        }
        Self {
            cards: people()
                .filter_map(|person| person.card_number.as_deref())
                .filter(|card| Number16::parse(card).is_some())
                .collect(),
            niks,
        }
    }

    pub(super) fn is_card(&self, nik: &str) -> bool {
        self.cards.contains(nik)
    }

    pub(super) fn holders(&self, nik: &str, person: &RawPerson) -> Holders {
        let name = name_of(person);
        let names = self.niks.get(nik).map_or(&[][..], Vec::as_slice);
        if names.len() < 2 {
            Holders::One
        } else if !name.is_empty() && names.iter().filter(|other| **other == name).count() > 1 {
            Holders::SamePerson
        } else {
            Holders::Others
        }
    }
}

/// Which of these may be one person with another: the same `K` and no
/// differing NIKs. `I` says where each stands.
pub(super) fn twins<I: Hash + Eq + Copy, K: Hash + Eq>(
    people: impl Iterator<Item = (I, K, Option<Number16>)>,
) -> HashSet<I> {
    let mut alike: HashMap<K, Vec<(I, Option<Number16>)>> = HashMap::new();
    for (at, key, nik) in people {
        alike.entry(key).or_default().push((at, nik));
    }
    let mut twins = HashSet::new();
    for people in alike.into_values().filter(|people| people.len() > 1) {
        let mut times: HashMap<&str, usize> = HashMap::new();
        for nik in people.iter().filter_map(|(_, nik)| nik.as_ref()) {
            *times.entry(nik.as_str()).or_default() += 1;
        }
        let someone_without = people.iter().any(|(_, nik)| nik.is_none());
        twins.extend(
            people
                .iter()
                .filter(|(_, nik)| {
                    someone_without || nik.as_ref().is_some_and(|nik| times[nik.as_str()] > 1)
                })
                .map(|(at, _)| *at),
        );
    }
    twins
}
