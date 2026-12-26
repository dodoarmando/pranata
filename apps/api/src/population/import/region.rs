//! Where a file's rows lead to: the region tree, found by what a file says of
//! it, and what the User says that words mean.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use sqlx::PgConnection;
use uuid::Uuid;

use super::{
    Choice, WordList,
    sheet::{RawPerson, RawPlace},
    words::{HamletNames, is_value, known, normalise},
};
use crate::{
    ApiError,
    population::{Place, places},
    writes::invalid,
};

/// What a text says. A dash or a dot in its place says nothing.
pub(super) fn said(text: Option<&str>) -> Option<&str> {
    text.filter(|text| text.contains(char::is_alphanumeric))
}

/// The number of an RT or RW, however it is written: "3", "003" or "RT 003".
pub(super) fn region_number(text: Option<&str>) -> Option<i16> {
    text?
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .ok()
}

/// What stands for the Hamlet in a file that names none: the RW of a row.
pub(super) fn rw_word(place: &RawPlace) -> String {
    said(place.rw.as_deref()).map_or_else(
        || "Tanpa RW".to_owned(),
        |text| match region_number(Some(text)) {
            Some(number) => format!("RW {number:03}"),
            None => format!("RW {text}"),
        },
    )
}

/// What a row's place comes to. Two rows of a Family with two of them live
/// apart.
#[derive(PartialEq, Eq, Hash)]
pub(super) enum Spot {
    /// The RW and the RT, in a Village with RWs.
    Rw(Option<i16>, Option<i16>),
    /// The Hamlet and the RT, in one without.
    Hamlet(Uuid, Option<i16>),
    /// A Hamlet that nobody matched yet.
    Unmatched(String, Option<i16>),
}

pub(super) struct Rt {
    pub(super) place: Place,
    pub(super) active: bool,
}

/// The region tree, found by what a file says of it.
pub(super) struct Region {
    pub(super) has_rw: bool,
    pub(super) hamlets: HamletNames<Uuid>,
    hamlet_ids: HashSet<Uuid>,
    pub(super) rts: HashMap<Spot, Rt>,
}

impl Region {
    pub(super) async fn read(conn: &mut PgConnection) -> Result<Self, ApiError> {
        let village = sqlx::query!("SELECT hamlet_term, region_has_rw FROM village WHERE id = 1")
            .fetch_optional(&mut *conn)
            .await
            .context("reading the village")?
            .ok_or(ApiError::NotFound("village_not_initialized"))?;
        let hamlets = sqlx::query!(
            r#"SELECT id, name AS "name!" FROM region_units WHERE level = 'hamlet' ORDER BY id"#
        )
        .fetch_all(&mut *conn)
        .await
        .context("reading the hamlets")?;
        let active: HashMap<Uuid, bool> =
            sqlx::query!("SELECT id, is_active FROM region_units WHERE level = 'rt'")
                .fetch_all(&mut *conn)
                .await
                .context("reading the RTs")?
                .into_iter()
                .map(|row| (row.id, row.is_active))
                .collect();
        let ids: Vec<Uuid> = active.keys().copied().collect();
        let rts = places(conn, &ids).await?.into_values().map(|place| {
            let spot = if village.region_has_rw {
                Spot::Rw(place.rw, Some(place.rt))
            } else {
                Spot::Hamlet(place.hamlet_id, Some(place.rt))
            };
            let active = active.get(&place.rt_id).copied().unwrap_or_default();
            (spot, Rt { place, active })
        });
        Ok(Self {
            has_rw: village.region_has_rw,
            hamlet_ids: hamlets.iter().map(|hamlet| hamlet.id).collect(),
            rts: rts.collect(),
            hamlets: HamletNames::new(
                &village.hamlet_term,
                hamlets.into_iter().map(|hamlet| (hamlet.name, hamlet.id)),
            ),
        })
    }

    /// Without the RTs that are not in `rts`.
    pub(super) fn only(mut self, rts: &[Uuid]) -> Self {
        self.rts.retain(|_, rt| rts.contains(&rt.place.rt_id));
        self
    }

    /// The RTs that the rows name, in the order of their ids.
    pub(super) fn rts_of(&self, people: &[RawPerson], choices: &Choices) -> Vec<Uuid> {
        let mut rts: Vec<Uuid> = people
            .iter()
            .filter_map(|person| self.rts.get(&self.spot(&person.place, choices)))
            .map(|rt| rt.place.rt_id)
            .collect();
        rts.sort_unstable();
        rts.dedup();
        rts
    }

    /// What two spellings of a word have in common.
    pub(super) fn key(&self, list: WordList, text: &str) -> String {
        if list == WordList::Hamlet {
            self.hamlets.key(text)
        } else {
            normalise(text)
        }
    }

    pub(super) fn hamlet(&self, place: &RawPlace, choices: &Choices) -> Option<Uuid> {
        let chosen = |text: &str| {
            choices
                .value(self, WordList::Hamlet, text)
                .and_then(|id| id.parse().ok())
        };
        match said(place.hamlet.as_deref()) {
            Some(text) => chosen(text).or_else(|| self.hamlets.find(text)),
            // A file without Hamlets has a choice for each of its RWs.
            None if choices.names_no_hamlet => chosen(&rw_word(place)),
            None => None,
        }
    }

    /// Whether a row names another Hamlet than the one of the RT that its RW
    /// led to.
    pub(super) fn contradicts(&self, place: &RawPlace, rt: &Rt, choices: &Choices) -> bool {
        said(place.hamlet.as_deref()).is_some_and(|text| {
            self.hamlet(place, choices) != Some(rt.place.hamlet_id)
                && self.hamlets.bare(text) != self.hamlets.bare(&rt.place.hamlet)
        })
    }

    /// What keeps two rows apart though their Hamlet and RT are the same: in a
    /// file without Hamlets, their RWs, whatever Hamlets are chosen for them.
    pub(super) fn apart(&self, place: &RawPlace, choices: &Choices) -> Option<String> {
        (!self.has_rw && choices.names_no_hamlet).then(|| rw_word(place))
    }

    pub(super) fn spot(&self, place: &RawPlace, choices: &Choices) -> Spot {
        let rt = region_number(place.rt.as_deref());
        if self.has_rw {
            return Spot::Rw(region_number(place.rw.as_deref()), rt);
        }
        match self.hamlet(place, choices) {
            Some(hamlet) => Spot::Hamlet(hamlet, rt),
            None => Spot::Unmatched(
                self.key(
                    WordList::Hamlet,
                    place.hamlet.as_deref().unwrap_or_default(),
                ),
                rt,
            ),
        }
    }
}

/// What the User says that words mean.
pub(super) struct Choices {
    meanings: HashMap<(WordList, String), String>,
    /// No row of the file names a Hamlet, so its RWs stand for them.
    pub(super) names_no_hamlet: bool,
}

impl Choices {
    /// # Errors
    /// 422 `validation_failed` when a value is not of its list.
    pub(super) fn new(
        choices: Vec<Choice>,
        region: &Region,
        people: &[RawPerson],
    ) -> Result<Self, ApiError> {
        let meanings = choices
            .into_iter()
            .map(|Choice { list, text, value }| {
                let is_hamlet = || {
                    list == WordList::Hamlet
                        && value
                            .parse()
                            .is_ok_and(|id| region.hamlet_ids.contains(&id))
                };
                if is_value(list, &value) || is_hamlet() {
                    Ok(((list, region.key(list, &text)), value))
                } else {
                    Err(ApiError::Validation(vec![invalid("choices", "invalid")]))
                }
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            meanings,
            names_no_hamlet: people
                .iter()
                .all(|person| said(person.place.hamlet.as_deref()).is_none()),
        })
    }

    fn value(&self, region: &Region, list: WordList, text: &str) -> Option<&str> {
        self.meanings
            .get(&(list, region.key(list, text)))
            .map(String::as_str)
    }

    /// The value of a word, from the User or known. `None` when nobody matched
    /// it.
    pub(super) fn meaning(&self, region: &Region, list: WordList, text: &str) -> Option<String> {
        self.value(region, list, text)
            .map(str::to_owned)
            .or_else(|| known(list, text))
    }
}

/// A place as a person reads it: "RT 003 RW 001 MAWAR".
pub(super) fn place_text(place: &RawPlace) -> String {
    let number = |level: &str, text: Option<&str>| {
        let text = said(text)?;
        Some(match region_number(Some(text)) {
            Some(number) => format!("{level} {number:03}"),
            None => format!("{level} {text}"),
        })
    };
    [
        number("RT", place.rt.as_deref()),
        number("RW", place.rw.as_deref()),
        said(place.hamlet.as_deref()).map(str::to_owned),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}
