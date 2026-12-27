//! Random years of a small village (D-91). [`World`] applies every step to its
//! own people and Families and never calls `recap`; [`Office`] stores months
//! as closing does. After each step both must agree.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use proptest::{collection::vec, prelude::*, sample::Index};
use time::{Date, Duration, macros::date};
use uuid::Uuid;

use super::{
    Balance, Change, ChangeKind, Facts, Four, Month, MonthRecap, Person, Row, Void,
    notes::{Correction, What},
    recap,
};
use crate::{
    ids::{ChangeId, FamilyId, ResidentId},
    population::{
        Counted,
        lists::{Citizenship, Sex},
    },
};

const STEPS: usize = 60;
/// Two in each of the three Hamlets.
const RTS: usize = 6;
const MOST_PEOPLE: usize = 12;

/// Every row balances, no figure is negative, and each month opens with the
/// closing of the one before.
pub(super) fn adds_up(months: &[MonthRecap]) {
    for month in months {
        for (hamlet, row) in &month.rows {
            let [opening, born, arrived, died, left, closing] = [
                row.opening.people,
                row.born,
                row.arrived,
                row.died,
                row.left,
                row.closing.people,
            ]
            .map(columns);
            for column in 0..4 {
                assert_eq!(
                    opening[column] + born[column] + arrived[column],
                    died[column] + left[column] + closing[column],
                    "column {column} of {hamlet} in {:?}",
                    month.month
                );
            }
            let figures = [opening, born, arrived, died, left, closing];
            assert!(figures.as_flattened().iter().all(|figure| *figure >= 0));
            assert!(row.opening.families >= 0 && row.closing.families >= 0);
        }
    }
    for pair in months.windows(2) {
        assert_eq!(pair[0].month.next(), pair[1].month);
        assert_eq!(
            balances(&pair[0], |row| row.closing),
            balances(&pair[1], |row| row.opening)
        );
    }
}

fn columns(four: Four) -> [i64; 4] {
    [four.wna_l, four.wna_p, four.wni_l, four.wni_p]
}

/// The balances of the Hamlets where someone lives.
fn balances(month: &MonthRecap, of: impl Fn(&Row) -> Balance) -> BTreeMap<Uuid, Balance> {
    let rows = month.rows.iter().map(|(hamlet, row)| (*hamlet, of(row)));
    rows.filter(|(_, balance)| *balance != Balance::default())
        .collect()
}

/// Count `people` anew, without the code under test.
fn count(people: &BTreeMap<ResidentId, Counted>) -> BTreeMap<Uuid, Balance> {
    let mut hamlets: BTreeMap<Uuid, Balance> = BTreeMap::new();
    for hamlet in people.values().map(|person| person.hamlet) {
        let there: Vec<_> = people.values().filter(|p| p.hamlet == hamlet).collect();
        let number = |sex, citizenship| {
            let same = there
                .iter()
                .filter(|p| p.sex == sex && p.citizenship == citizenship);
            i64::try_from(same.count()).unwrap()
        };
        let families: HashSet<FamilyId> = there.iter().map(|p| p.family).collect();
        let balance = Balance {
            people: Four {
                wna_l: number(Sex::Male, Citizenship::Wna),
                wna_p: number(Sex::Female, Citizenship::Wna),
                wni_l: number(Sex::Male, Citizenship::Wni),
                wni_p: number(Sex::Female, Citizenship::Wni),
            },
            families: i64::try_from(families.len()).unwrap(),
        };
        hamlets.insert(hamlet, balance);
    }
    hamlets
}

/// Someone who enters the Village.
#[derive(Debug, Clone, Copy)]
struct Newcomer {
    sex: Sex,
    citizenship: Citizenship,
}

/// One step. An [`Index`] picks among whatever fits at that moment; a step
/// that nothing fits does nothing. `back` is how many days ago it happened.
#[derive(Debug, Clone)]
enum Step {
    Wait {
        days: i64,
    },
    Birth {
        family: Index,
        child: Newcomer,
        back: i64,
    },
    Death {
        who: Index,
        back: i64,
    },
    /// A whole new Family.
    ArriveAsFamily {
        rt: usize,
        members: Vec<Newcomer>,
        back: i64,
    },
    ArriveIntoFamily {
        family: Index,
        member: Newcomer,
        back: i64,
    },
    /// Into a Family in which nobody is left, perhaps at another RT.
    ArriveIntoEmptied {
        family: Index,
        rt: usize,
        member: Newcomer,
        back: i64,
    },
    /// Someone who left comes back into a Family, theirs or another one.
    Return {
        who: Index,
        family: Index,
        rt: usize,
        back: i64,
    },
    Depart {
        family: Index,
        members: Members,
        back: i64,
    },
    Move {
        families: Vec<Index>,
        rt: usize,
        back: i64,
    },
    Split {
        movers: Vec<Index>,
        rt: usize,
        back: i64,
    },
    Join {
        movers: Vec<Index>,
        family: Index,
        back: i64,
    },
    CorrectSex {
        who: Index,
    },
    CorrectCitizenship {
        who: Index,
    },
    Void {
        change: Index,
    },
    Close,
    Reopen,
    Send,
}

#[derive(Debug, Clone, Copy)]
enum Members {
    All,
    One(Index),
}

fn index() -> impl Strategy<Value = Index> {
    any::<Index>()
}

fn back() -> impl Strategy<Value = i64> {
    0..=70_i64
}

fn newcomer() -> impl Strategy<Value = Newcomer> {
    (
        prop_oneof![Just(Sex::Male), Just(Sex::Female)],
        prop_oneof![3 => Just(Citizenship::Wni), 1 => Just(Citizenship::Wna)],
    )
        .prop_map(|(sex, citizenship)| Newcomer { sex, citizenship })
}

fn members() -> impl Strategy<Value = Members> {
    prop_oneof![Just(Members::All), index().prop_map(Members::One)]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        // The first is what a failing case shrinks to: waiting no days.
        4 => (0..=25_i64).prop_map(|days| Step::Wait { days }),
        2 => (index(), newcomer(), back())
            .prop_map(|(family, child, back)| Step::Birth { family, child, back }),
        2 => (index(), back()).prop_map(|(who, back)| Step::Death { who, back }),
        1 => (0..RTS, vec(newcomer(), 1..=3), back())
            .prop_map(|(rt, members, back)| Step::ArriveAsFamily { rt, members, back }),
        1 => (index(), newcomer(), back())
            .prop_map(|(family, member, back)| Step::ArriveIntoFamily { family, member, back }),
        1 => (index(), 0..RTS, newcomer(), back()).prop_map(|(family, rt, member, back)| {
            Step::ArriveIntoEmptied { family, rt, member, back }
        }),
        2 => (index(), index(), 0..RTS, back())
            .prop_map(|(who, family, rt, back)| Step::Return { who, family, rt, back }),
        2 => (index(), members(), back())
            .prop_map(|(family, members, back)| Step::Depart { family, members, back }),
        3 => (vec(index(), 1..=3), 0..RTS, back())
            .prop_map(|(families, rt, back)| Step::Move { families, rt, back }),
        2 => (vec(index(), 1..=3), 0..RTS, back())
            .prop_map(|(movers, rt, back)| Step::Split { movers, rt, back }),
        2 => (vec(index(), 1..=3), index(), back())
            .prop_map(|(movers, family, back)| Step::Join { movers, family, back }),
        1 => index().prop_map(|who| Step::CorrectSex { who }),
        1 => index().prop_map(|who| Step::CorrectCitizenship { who }),
        4 => index().prop_map(|change| Step::Void { change }),
        3 => Just(Step::Close),
        1 => Just(Step::Reopen),
        2 => Just(Step::Send),
    ]
}

fn hamlet(rt: usize) -> Uuid {
    Uuid::from_u128(u128::try_from(rt / 2).unwrap() + 1)
}

fn pick<T: Copy>(from: &[T], index: Index) -> Option<T> {
    (!from.is_empty()).then(|| *index.get(from))
}

fn pick_some<T: Copy + Ord>(from: &[T], indexes: &[Index]) -> BTreeSet<T> {
    indexes.iter().filter_map(|i| pick(from, *i)).collect()
}

#[derive(Debug, Clone)]
struct Resident {
    now: Newcomer,
    sex_corrected_on: Option<Date>,
    citizenship_corrected_on: Option<Date>,
    /// By its place in [`World::families`]; `None` is not in the Village.
    family: Option<usize>,
}

/// A change with what the world needs to take it back.
#[derive(Debug, Clone)]
struct Recorded {
    change: Change,
    /// Resident, and Family before and after.
    people: Vec<(usize, Option<usize>, Option<usize>)>,
    /// Family, and RT before and after.
    families: Vec<(usize, usize, usize)>,
    created: Option<usize>,
}

impl Recorded {
    fn stands(&self) -> bool {
        self.change.void.is_none()
    }

    /// It brought `who` into the Village, out of it or into another Family.
    fn places(&self, who: usize) -> bool {
        self.people
            .iter()
            .any(|(id, before, after)| *id == who && before != after)
    }

    fn moves(&self, family: usize) -> bool {
        self.families.iter().any(|(id, ..)| *id == family)
    }

    /// It took someone out of that Family.
    fn takes_from(&self, family: usize) -> bool {
        self.people
            .iter()
            .any(|(_, before, after)| *before == Some(family) && before != after)
    }

    /// Someone enters, leaves or stays in that Family with it.
    fn touches(&self, family: usize) -> bool {
        let it = Some(family);
        self.moves(family)
            || self
                .people
                .iter()
                .any(|(_, before, after)| *before == it || *after == it)
    }
}

/// The Village as it is, and everything that was recorded about it.
#[derive(Debug, Clone)]
struct World {
    today: Date,
    residents: Vec<Resident>,
    /// The RT of each Family.
    families: Vec<usize>,
    log: Vec<Recorded>,
    seq: i64,
}

impl World {
    fn resident_id(who: usize) -> ResidentId {
        ResidentId(Uuid::from_u128(u128::try_from(who).unwrap() + 1))
    }

    fn family_id(family: usize) -> FamilyId {
        FamilyId(Uuid::from_u128(u128::try_from(family).unwrap() + 1))
    }

    fn next_seq(&mut self) -> i64 {
        self.seq += 1;
        self.seq
    }

    fn active(&self) -> Vec<usize> {
        let everyone = 0..self.residents.len();
        everyone
            .filter(|who| self.residents[*who].family.is_some())
            .collect()
    }

    fn members(&self, family: usize) -> Vec<usize> {
        let active = self.active().into_iter();
        active
            .filter(|who| self.residents[*who].family == Some(family))
            .collect()
    }

    /// The Families with someone in them, or those without.
    fn lived_in(&self, lived_in: bool) -> Vec<usize> {
        (0..self.families.len())
            .filter(|family| self.members(*family).is_empty() != lived_in)
            .collect()
    }

    fn has_room_for(&self, newcomers: usize) -> bool {
        self.active().len() + newcomers <= MOST_PEOPLE
    }

    fn enter(&mut self, newcomer: Newcomer) -> usize {
        self.residents.push(Resident {
            now: newcomer,
            sex_corrected_on: None,
            citizenship_corrected_on: None,
            family: None,
        });
        self.residents.len() - 1
    }

    /// Everyone in the Village, as a count would find them today.
    fn counted(&self) -> BTreeMap<ResidentId, Counted> {
        let active = self.active().into_iter();
        active
            .filter_map(|who| {
                let resident = &self.residents[who];
                let family = resident.family?;
                let counted = Counted {
                    family: Self::family_id(family),
                    hamlet: hamlet(self.families[family]),
                    sex: resident.now.sex,
                    citizenship: resident.now.citizenship,
                };
                Some((Self::resident_id(who), counted))
            })
            .collect()
    }

    /// The newest change of someone's place that still stands.
    fn newest_of(&self, who: usize) -> Option<&Recorded> {
        let mut newest_first = self.log.iter().rev();
        newest_first.find(|recorded| recorded.stands() && recorded.places(who))
    }

    /// Those who left and were not voided away; the dead do not come back.
    fn who_left(&self) -> Vec<usize> {
        (0..self.residents.len())
            .filter(|who| {
                self.residents[*who].family.is_none()
                    && self
                        .newest_of(*who)
                        .is_some_and(|newest| newest.change.kind == ChangeKind::Departure)
            })
            .collect()
    }

    /// Record a change `back` days ago, or on the first day the rules of D-80
    /// allow: not before the newest change of anyone it concerns, not before a
    /// Family it needs came into being or was last moved. An Arrival that brings
    /// an emptied Family to another RT is not before the last one left it.
    fn record(
        &mut self,
        kind: ChangeKind,
        back: i64,
        people: Vec<(usize, Option<usize>, Option<usize>)>,
        families: Vec<(usize, usize, usize)>,
        created: Option<usize>,
    ) {
        let changing = people.iter().filter(|(_, from, to)| from != to);
        let of_people = changing
            .clone()
            .filter_map(|(who, ..)| self.newest_of(*who))
            .map(|newest| newest.change.happened_on);
        let entered: BTreeSet<usize> = changing.filter_map(|(_, _, to)| *to).collect();
        let standing = self.log.iter().filter(|recorded| recorded.stands());
        let of_families = standing
            .filter(|recorded| {
                recorded
                    .created
                    .is_some_and(|family| entered.contains(&family))
                    || families.iter().any(|(family, ..)| {
                        recorded.moves(*family)
                            || recorded.created == Some(*family)
                            || kind == ChangeKind::Arrival && recorded.takes_from(*family)
                    })
            })
            .map(|recorded| recorded.change.happened_on);
        let earliest = of_people.chain(of_families).max();
        let wanted = self.today - Duration::days(back);
        let happened_on = earliest.map_or(wanted, |earliest| wanted.max(earliest));

        for (who, _, to) in &people {
            self.residents[*who].family = *to;
        }
        for (family, _, to) in &families {
            self.families[*family] = *to;
        }
        let seq = self.next_seq();
        let change = Change {
            id: ChangeId(Uuid::from_u128(u128::try_from(self.log.len()).unwrap() + 1)),
            seq,
            kind,
            happened_on,
            record_correction: false,
            people: people
                .iter()
                .map(|(who, from, to)| {
                    (
                        Self::resident_id(*who),
                        from.map(Self::family_id),
                        to.map(Self::family_id),
                    )
                })
                .collect(),
            families: families
                .iter()
                .map(|(family, from, to)| (Self::family_id(*family), hamlet(*from), hamlet(*to)))
                .collect(),
            counted_in: None,
            void: None,
        };
        self.log.push(Recorded {
            change,
            people,
            families,
            created,
        });
    }

    /// The open month that counts `change` or its void, when the first open one
    /// is `first_open`; `true` for the void.
    fn counts_in(change: &Change, first_open: Month) -> Option<(Month, bool)> {
        match (change.counted_in, change.void) {
            (None, None) => Some((Month::of(change.happened_on).max(first_open), false)),
            (Some(_), Some(void)) if void.counted_in.is_none() => Some((first_open, true)),
            _ => None,
        }
    }

    /// Everyone who enters the Village in an open month, with that month.
    fn entries(&self, first_open: Month) -> HashSet<(Month, ResidentId)> {
        let mut entries = HashSet::new();
        for change in self.log.iter().map(|recorded| &recorded.change) {
            let Some((month, void)) = Self::counts_in(change, first_open) else {
                continue;
            };
            for (who, before, after) in &change.people {
                let (from, to) = if void {
                    (after, before)
                } else {
                    (before, after)
                };
                if from.is_none() && to.is_some() {
                    entries.insert((month, *who));
                }
            }
        }
        entries
    }

    /// Take back a change on which no later one that stands builds.
    fn void(&mut self, change: Index) {
        let free: Vec<usize> = (0..self.log.len())
            .filter(|at| {
                let old = &self.log[*at];
                let mut later = self.log[at + 1..].iter().filter(|later| later.stands());
                old.stands()
                    && !later.any(|later| {
                        old.people
                            .iter()
                            .any(|(who, ..)| old.places(*who) && later.places(*who))
                            || old.families.iter().any(|(family, ..)| later.moves(*family))
                            || old.created.is_some_and(|family| later.touches(family))
                    })
            })
            .collect();
        let Some(at) = pick(&free, change) else {
            return;
        };
        let seq = self.next_seq();
        let old = &mut self.log[at];
        old.change.void = Some(Void {
            seq,
            counted_in: None,
        });
        for (who, from, to) in &old.people {
            if from != to {
                self.residents[*who].family = *from;
            }
        }
        for (family, from, _) in &old.families {
            self.families[*family] = *from;
        }
    }

    /// Do `step`; closing and what follows it is for the [`Office`].
    fn apply(&mut self, step: &Step) {
        match step {
            Step::Wait { days } => self.today += Duration::days(*days),
            Step::Birth {
                family,
                child,
                back,
            } => self.join_newcomer(ChangeKind::Birth, *family, *child, *back),
            Step::ArriveIntoFamily {
                family,
                member,
                back,
            } => self.join_newcomer(ChangeKind::Arrival, *family, *member, *back),
            Step::Death { who, back } => {
                if let Some(who) = pick(&self.active(), *who) {
                    let people = vec![(who, self.residents[who].family, None)];
                    self.record(ChangeKind::Death, *back, people, Vec::new(), None);
                }
            }
            Step::ArriveAsFamily { rt, members, back } => {
                self.arrive_as_family(*rt, members, *back);
            }
            Step::ArriveIntoEmptied {
                family,
                rt,
                member,
                back,
            } => {
                if let Some(family) = pick(&self.lived_in(false), *family)
                    && self.has_room_for(1)
                {
                    let people = vec![(self.enter(*member), None, Some(family))];
                    let families = self.relocation(family, *rt);
                    self.record(ChangeKind::Arrival, *back, people, families, None);
                }
            }
            Step::Return {
                who,
                family,
                rt,
                back,
            } => self.come_back(*who, *family, *rt, *back),
            Step::Depart {
                family,
                members,
                back,
            } => self.depart(*family, *members, *back),
            Step::Move { families, rt, back } => self.relocate(families, *rt, *back),
            Step::Split { movers, rt, back } => {
                let movers = pick_some(&self.active(), movers);
                if !movers.is_empty() {
                    self.families.push(*rt);
                    let family = self.families.len() - 1;
                    self.regroup(&movers, family, Some(family), *back);
                }
            }
            Step::Join {
                movers,
                family,
                back,
            } => {
                if let Some(family) = pick(&self.lived_in(true), *family) {
                    let mut movers = pick_some(&self.active(), movers);
                    movers.retain(|who| self.residents[*who].family != Some(family));
                    if !movers.is_empty() {
                        self.regroup(&movers, family, None, *back);
                    }
                }
            }
            Step::CorrectSex { who } => self.correct(*who, |resident, today| {
                resident.now.sex = match resident.now.sex {
                    Sex::Male => Sex::Female,
                    Sex::Female => Sex::Male,
                };
                resident.sex_corrected_on = Some(today);
            }),
            Step::CorrectCitizenship { who } => self.correct(*who, |resident, today| {
                resident.now.citizenship = match resident.now.citizenship {
                    Citizenship::Wni => Citizenship::Wna,
                    Citizenship::Wna => Citizenship::Wni,
                };
                resident.citizenship_corrected_on = Some(today);
            }),
            Step::Void { change } => self.void(*change),
            Step::Close | Step::Reopen | Step::Send => {}
        }
    }

    fn arrive_as_family(&mut self, rt: usize, members: &[Newcomer], back: i64) {
        if !self.has_room_for(members.len()) {
            return;
        }
        self.families.push(rt);
        let family = self.families.len() - 1;
        let people = members
            .iter()
            .map(|member| (self.enter(*member), None, Some(family)))
            .collect();
        self.record(ChangeKind::Arrival, back, people, Vec::new(), Some(family));
    }

    fn come_back(&mut self, who: Index, family: Index, rt: usize, back: i64) {
        let all: Vec<usize> = (0..self.families.len()).collect();
        if let Some(who) = pick(&self.who_left(), who)
            && let Some(family) = pick(&all, family)
            && self.has_room_for(1)
        {
            let families = if self.members(family).is_empty() {
                self.relocation(family, rt)
            } else {
                Vec::new()
            };
            let people = vec![(who, None, Some(family))];
            self.record(ChangeKind::Arrival, back, people, families, None);
        }
    }

    fn depart(&mut self, family: Index, members: Members, back: i64) {
        if let Some(family) = pick(&self.lived_in(true), family) {
            let mut leaving = self.members(family);
            if let Members::One(index) = members {
                leaving = pick(&leaving, index).into_iter().collect();
            }
            let people = leaving
                .into_iter()
                .map(|who| (who, Some(family), None))
                .collect();
            self.record(ChangeKind::Departure, back, people, Vec::new(), None);
        }
    }

    fn join_newcomer(&mut self, kind: ChangeKind, family: Index, newcomer: Newcomer, back: i64) {
        if let Some(family) = pick(&self.lived_in(true), family)
            && self.has_room_for(1)
        {
            let people = vec![(self.enter(newcomer), None, Some(family))];
            self.record(kind, back, people, Vec::new(), None);
        }
    }

    /// The change of RT of a Family, if it is one.
    fn relocation(&self, family: usize, rt: usize) -> Vec<(usize, usize, usize)> {
        let from = self.families[family];
        if from == rt {
            Vec::new()
        } else {
            vec![(family, from, rt)]
        }
    }

    fn relocate(&mut self, families: &[Index], rt: usize, back: i64) {
        let picked = pick_some(&self.lived_in(true), families);
        let families: Vec<_> = picked
            .iter()
            .flat_map(|family| self.relocation(*family, rt))
            .collect();
        if families.is_empty() {
            return;
        }
        let people = families
            .iter()
            .flat_map(|(family, ..)| {
                let members = self.members(*family).into_iter();
                members.map(|who| (who, Some(*family), Some(*family)))
            })
            .collect();
        self.record(ChangeKind::Move, back, people, families, None);
    }

    fn regroup(
        &mut self,
        movers: &BTreeSet<usize>,
        family: usize,
        created: Option<usize>,
        back: i64,
    ) {
        let people = movers
            .iter()
            .map(|who| (*who, self.residents[*who].family, Some(family)))
            .collect();
        self.record(ChangeKind::Regroup, back, people, Vec::new(), created);
    }

    /// Anyone's record can be corrected, also that of someone who left.
    fn correct(&mut self, who: Index, change: impl Fn(&mut Resident, Date)) {
        let everyone: Vec<usize> = (0..self.residents.len()).collect();
        if let Some(who) = pick(&everyone, who) {
            change(&mut self.residents[who], self.today);
        }
    }
}

/// A closed or Sent month.
#[derive(Debug, Clone)]
struct Stored {
    recap: MonthRecap,
    sent: bool,
}

/// The stored months, kept as closing, reopening and sending keep them.
#[derive(Debug, Clone)]
struct Office {
    first_month: Month,
    baseline: BTreeMap<ResidentId, Counted>,
    stored: Vec<Stored>,
}

impl Office {
    fn facts(&self, world: &World) -> Facts {
        let last = self.stored.last();
        Facts {
            first_open: last.map_or(self.first_month, |month| month.recap.month.next()),
            book: last.map_or_else(|| self.baseline.clone(), |month| month.recap.people.clone()),
            changes: world
                .log
                .iter()
                .map(|recorded| recorded.change.clone())
                .collect(),
            people: world
                .residents
                .iter()
                .enumerate()
                .map(|(who, resident)| {
                    let person = Person {
                        sex: resident.now.sex,
                        citizenship: resident.now.citizenship,
                        sex_corrected_on: resident.sex_corrected_on,
                        citizenship_corrected_on: resident.citizenship_corrected_on,
                    };
                    (World::resident_id(who), person)
                })
                .collect(),
            family_hamlets: world
                .families
                .iter()
                .enumerate()
                .map(|(family, rt)| (World::family_id(family), hamlet(*rt)))
                .collect(),
        }
    }

    fn open(&self, world: &World) -> Vec<MonthRecap> {
        recap(&self.facts(world), Month::of(world.today)).unwrap()
    }

    fn close(&mut self, world: &mut World) {
        let open = self.facts(world).first_open;
        if open.last_day() >= world.today || self.stored.last().is_some_and(|month| !month.sent) {
            return;
        }
        let before = self.open(world);
        let recap = before[0].clone();
        for recorded in &mut world.log {
            let change = &mut recorded.change;
            for counted in recap.changes.iter().filter(|one| one.id == change.id) {
                if counted.void {
                    change.void.as_mut().unwrap().counted_in = Some(recap.month);
                } else {
                    change.counted_in = Some(recap.month);
                }
            }
        }
        self.stored.push(Stored { recap, sent: false });

        assert_eq!(self.open(world), before[1..], "closing changed a month");
        let (mut reopened, mut unstamped) = (self.clone(), world.clone());
        reopened.reopen(&mut unstamped);
        assert_eq!(reopened.open(&unstamped), before, "reopening left a trace");
    }

    fn reopen(&mut self, world: &mut World) {
        let Some(month) = self.stored.pop_if(|month| !month.sent) else {
            return;
        };
        for recorded in &mut world.log {
            let change = &mut recorded.change;
            let stamps = [
                Some(&mut change.counted_in),
                change.void.as_mut().map(|void| &mut void.counted_in),
            ];
            for stamp in stamps.into_iter().flatten() {
                if *stamp == Some(month.recap.month) {
                    *stamp = None;
                }
            }
        }
    }

    /// In each open month everyone is counted under the values of the book, or
    /// under those of today from the month of the correction on, each value by
    /// itself. Who entered in an open month has those of today.
    fn check_corrections(&self, world: &World, open: &[MonthRecap]) {
        let Facts {
            first_open,
            book,
            people,
            ..
        } = self.facts(world);
        let entries = world.entries(first_open);
        let mut opening = &book;
        for month in open {
            for (who, counted) in &month.people {
                let now = &people[who];
                let mut entered = entries.iter().filter(|(_, id)| id == who);
                let entered = entered.any(|(at, _)| *at <= month.month);
                let is_now = |corrected_on: Option<Date>| {
                    entered || corrected_on.is_some_and(|on| Month::of(on) <= month.month)
                };
                let sex = if is_now(now.sex_corrected_on) {
                    now.sex
                } else {
                    book[who].sex
                };
                let citizenship = if is_now(now.citizenship_corrected_on) {
                    now.citizenship
                } else {
                    book[who].citizenship
                };
                assert_eq!(
                    (counted.sex, counted.citizenship),
                    (sex, citizenship),
                    "{who:?} in {:?}",
                    month.month
                );
            }
            assert_eq!(balances(month, |row| row.closing), count(&month.people));

            // The notes tell of everyone who was there when the month opened
            // and was counted under another value later in it.
            let mut expected = BTreeMap::new();
            for (who, before) in opening {
                let after = if entries.contains(&(month.month, *who)) {
                    (people[who].sex, people[who].citizenship)
                } else if let Some(counted) = month.people.get(who) {
                    (counted.sex, counted.citizenship)
                } else {
                    continue;
                };
                let correction = match (before.sex != after.0, before.citizenship != after.1) {
                    (true, true) => Correction::Both,
                    (true, false) => Correction::Sex,
                    (false, true) => Correction::Citizenship,
                    (false, false) => continue,
                };
                *expected.entry(correction).or_default() += 1;
            }
            let mut told: BTreeMap<Correction, i64> = BTreeMap::new();
            for note in month.rows.values().flat_map(|row| &row.notes) {
                if let What::Corrected(correction) = note.what {
                    *told.entry(correction).or_default() += note.people;
                }
            }
            assert_eq!(told, expected, "in {:?}", month.month);
            opening = &month.people;
        }
    }

    /// The movements of a month lead from the people it opened with to those it
    /// closed with; only sex and citizenship also change by a correction.
    fn check_movements(&self, open: &[MonthRecap]) {
        let last = self.stored.last();
        let mut opening = last.map_or(&self.baseline, |month| &month.recap.people);
        for month in open {
            let mut there = opening.clone();
            for movement in month.changes.iter().flat_map(|change| &change.movements) {
                let before = match movement.after {
                    Some(after) => there.insert(movement.resident, after),
                    None => there.remove(&movement.resident),
                };
                assert_eq!(before, movement.before, "{movement:?}");
            }
            let place =
                |(who, person): (&ResidentId, &Counted)| (*who, person.family, person.hamlet);
            assert!(there.iter().map(place).eq(month.people.iter().map(place)));
            opening = &month.people;
        }
    }

    /// An Arrival that brings an emptied Family to another RT takes along nobody
    /// who had left it by then: their leaving counts in no later month.
    fn check_arrivals(world: &World, open: &[MonthRecap]) {
        for month in open {
            for counted in &month.changes {
                let mut log = world.log.iter();
                let at = log.position(|recorded| recorded.change.id == counted.id);
                let (earlier, arrival) = (&world.log[..at.unwrap()], &world.log[at.unwrap()]);
                if counted.void || arrival.change.kind != ChangeKind::Arrival {
                    continue;
                }
                for movement in &counted.movements {
                    let Some(before) = movement.before else {
                        continue;
                    };
                    let leaves_later = |recorded: &Recorded| {
                        let mut people = recorded.change.people.iter();
                        people.any(|(who, from, to)| {
                            *who == movement.resident && from != to && *from == Some(before.family)
                        }) && World::counts_in(&recorded.change, open[0].month)
                            .is_some_and(|(at, _)| at > month.month)
                    };
                    assert!(
                        !earlier.iter().any(leaves_later),
                        "{movement:?} with {arrival:?}"
                    );
                }
            }
        }
    }

    /// Each open month has as many born and died in the whole Village as the
    /// world recorded for it. A stored month was the first open one before it
    /// was closed.
    fn check_totals(world: &World, open: &[MonthRecap]) {
        for month in open {
            let recorded = |kind| -> i64 {
                let changes = world.log.iter().map(|recorded| &recorded.change);
                let counted = changes.filter(|change| {
                    change.kind == kind
                        && World::counts_in(change, open[0].month) == Some((month.month, false))
                });
                counted
                    .map(|change| i64::try_from(change.people.len()).unwrap())
                    .sum()
            };
            let total = |column: fn(&Row) -> Four| -> i64 {
                let rows = month.rows.values();
                rows.flat_map(|row| columns(column(row))).sum()
            };
            let at = month.month;
            assert_eq!(total(|row| row.born), recorded(ChangeKind::Birth), "{at:?}");
            assert_eq!(total(|row| row.died), recorded(ChangeKind::Death), "{at:?}");
        }
    }

    /// Everything that must hold after every step.
    fn check(&self, world: &World) {
        let open = self.open(world);
        self.check_corrections(world, &open);
        self.check_movements(&open);
        Self::check_arrivals(world, &open);
        Self::check_totals(world, &open);
        let stored = self.stored.iter().map(|month| &month.recap);
        let months: Vec<MonthRecap> = stored.chain(&open).cloned().collect();
        adds_up(&months);

        let baseline = count(&self.baseline);
        let first = months.first();
        assert!(first.is_none_or(|month| month.month == self.first_month));
        assert!(first.is_none_or(|month| balances(month, |row| row.opening) == baseline));

        // The first month may lie ahead, and then nothing has changed yet.
        let there = world.counted();
        let last = months.last();
        assert_eq!(last.map_or(&self.baseline, |month| &month.people), &there);
        let closing = last.map_or(baseline, |month| balances(month, |row| row.closing));
        assert_eq!(closing, count(&there));

        // That a stored month stays as it is can only be seen where it is
        // stored: Task 7 of the plan of R2-C tests it through the database.

        // Each change counts once. A void counts too, but only when the change
        // did, and otherwise neither does.
        let mut counted = HashSet::new();
        for change in months.iter().flat_map(|month| &month.changes) {
            assert!(
                counted.insert((change.id, change.void)),
                "{change:?} counts twice"
            );
        }
        let expected = world.log.iter().flat_map(|recorded| {
            let change = &recorded.change;
            let voided = change.void.is_some();
            let itself = change.counted_in.is_some() || !voided;
            let void = change.counted_in.is_some() && voided;
            [(itself, (change.id, false)), (void, (change.id, true))]
        });
        let expected = expected.filter_map(|(counts, change)| counts.then_some(change));
        assert_eq!(counted, expected.collect());
    }
}

/// 1,000 cases, or as many as `PROPTEST_CASES` says.
fn config() -> ProptestConfig {
    let mut config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = 1_000;
    }
    config
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn a_random_recap_adds_up(
        families in vec((0..RTS, vec(newcomer(), 1..=3)), 1..=4),
        next_month in any::<bool>(),
        steps in vec(step(), STEPS),
    ) {
        let mut world = World {
            today: date!(2027 - 11 - 20),
            residents: Vec::new(),
            families: Vec::new(),
            log: Vec::new(),
            seq: 0,
        };
        for (rt, members) in families {
            world.families.push(rt);
            for member in members {
                let who = world.enter(member);
                world.residents[who].family = Some(world.families.len() - 1);
            }
        }
        let this_month = Month::of(world.today);
        let mut office = Office {
            first_month: if next_month { this_month.next() } else { this_month },
            baseline: world.counted(),
            stored: Vec::new(),
        };
        for step in &steps {
            match step {
                Step::Close => office.close(&mut world),
                Step::Reopen => office.reopen(&mut world),
                Step::Send => {
                    if let Some(month) = office.stored.last_mut() {
                        month.sent = true;
                    }
                }
                step => world.apply(step),
            }
            office.check(&world);
        }
    }
}
