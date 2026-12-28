//! The Monthly Recap (D-81) as a pure function: it replays the dated changes
//! over the people of the last stored month. This is the only place that knows
//! how a change is counted. [`facts`] reads what it needs, and [`stored`] is what
//! the books tell of the outcome.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fmt,
};

use serde::{Deserialize, Serialize};
use time::{Date, Duration};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    Counted,
    lists::{Citizenship, Sex},
};
use crate::ids::{ChangeId, FamilyId, ResidentId};

pub mod facts;
pub mod notes;
#[cfg(test)]
mod random;
pub mod stored;
#[cfg(test)]
mod tests;

use notes::{Correction, Direction, Event, Note, What};

/// The first day of a month. The only type for a month in this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month(Date);

impl Month {
    /// The month `date` is in.
    #[must_use]
    pub fn of(date: Date) -> Self {
        Self(date - Duration::days(i64::from(date.day()) - 1))
    }

    /// The month that `YYYY-MM` names, and nothing else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (year, month) = text.split_once('-')?;
        let digits = |part: &str, length| {
            part.len() == length && part.bytes().all(|byte| byte.is_ascii_digit())
        };
        if !digits(year, 4) || !digits(month, 2) {
            return None;
        }
        let month = month.parse::<u8>().ok()?.try_into().ok()?;
        Date::from_calendar_date(year.parse().ok()?, month, 1)
            .ok()
            .map(Self)
    }

    #[must_use]
    pub fn next(self) -> Self {
        // 31 days after the first of a month is always in the next one.
        Self::of(self.0 + Duration::days(31))
    }

    #[must_use]
    pub const fn first_day(self) -> Date {
        self.0
    }

    #[must_use]
    pub fn last_day(self) -> Date {
        self.next().0 - Duration::DAY
    }
}

/// As [`Month::parse`] reads it.
impl fmt::Display for Month {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}", self.0.year(), u8::from(self.0.month()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Birth,
    Death,
    Arrival,
    Departure,
    /// An Internal Move.
    Move,
    /// A split or a join.
    Regroup,
}

impl ChangeKind {
    /// The word stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Birth => "birth",
            Self::Death => "death",
            Self::Arrival => "arrival",
            Self::Departure => "departure",
            Self::Move => "move",
            Self::Regroup => "regroup",
        }
    }

    pub(in crate::population) fn from_db(value: &str) -> anyhow::Result<Self> {
        match value {
            "birth" => Ok(Self::Birth),
            "death" => Ok(Self::Death),
            "arrival" => Ok(Self::Arrival),
            "departure" => Ok(Self::Departure),
            "move" => Ok(Self::Move),
            "regroup" => Ok(Self::Regroup),
            other => anyhow::bail!("unknown stored kind of change {other}"),
        }
    }
}

/// One dated change, with what it changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub id: ChangeId,
    /// Its place in the order in which changes were recorded.
    pub seq: i64,
    pub kind: ChangeKind,
    pub happened_on: Date,
    /// Someone was missing in the records, or should never have been there.
    pub record_correction: bool,
    /// Family before and after; `None` is not in the Village. Someone whose
    /// Family stays the same may be left out.
    pub people: Vec<(ResidentId, Option<FamilyId>, Option<FamilyId>)>,
    /// Hamlet before and after, of a Family that changed its RT. Whoever is in
    /// it at that point of the replay goes along. So an Arrival that brings an
    /// emptied Family to another RT, and a Move of one that was used again, must
    /// not be dated before the last standing change that took someone out of it
    /// before that: in an earlier open month they would still be there and be
    /// counted as moved. The replay cannot refuse that, because someone whose
    /// leaving is voided later does go along; it is refused when the change is
    /// recorded.
    pub families: Vec<(FamilyId, Uuid, Uuid)>,
    /// The stored month that counted it.
    pub counted_in: Option<Month>,
    pub void: Option<Void>,
}

/// The void of a change. It has a place in the order and a stamp of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Void {
    pub seq: i64,
    pub counted_in: Option<Month>,
}

/// What is recorded about someone now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Person {
    pub sex: Sex,
    pub citizenship: Citizenship,
    /// When each was last corrected. One date for both would move the earlier
    /// correction into the month of the later one.
    pub sex_corrected_on: Option<Date>,
    pub citizenship_corrected_on: Option<Date>,
}

/// Everything the open months are computed from.
#[derive(Debug, Clone)]
pub struct Facts {
    /// The month after the last stored one.
    pub first_open: Month,
    /// The people of the last stored month.
    pub book: BTreeMap<ResidentId, Counted>,
    pub changes: Vec<Change>,
    /// At least everyone in the book and in the changes.
    pub people: HashMap<ResidentId, Person>,
    /// Where each Family is now, also one with nobody left in it.
    pub family_hamlets: HashMap<FamilyId, Uuid>,
}

/// The four columns that the form has for people.
///
/// Closed months are stored with it, so a field is only ever added, with a
/// default, and never renamed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Four {
    pub wna_l: i64,
    pub wna_p: i64,
    pub wni_l: i64,
    pub wni_p: i64,
}

/// How many there are at one moment.
///
/// Closed months are stored with it, so a field is only ever added, with a
/// default, and never renamed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Balance {
    pub people: Four,
    /// Those with someone in them.
    pub families: i64,
}

/// One Hamlet in one month.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub opening: Balance,
    pub born: Four,
    pub arrived: Four,
    pub died: Four,
    pub left: Four,
    pub closing: Balance,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonthRecap {
    pub month: Month,
    /// By Hamlet. One where nobody lives and nothing happened has no row.
    pub rows: BTreeMap<Uuid, Row>,
    /// What the month counted, in its order. Corrections of a sex or citizenship
    /// are not here: they are no dated change, and only the rows count them.
    pub changes: Vec<CountedChange>,
    /// Everyone at the end of the month.
    pub people: BTreeMap<ResidentId, Counted>,
}

/// A change that a month counted, or the void of one. Closing stamps the change
/// or its void with the month, and the Mutation Register (B.2) lists the
/// movements, so that it agrees with the recap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CountedChange {
    pub id: ChangeId,
    /// The month counted the void of the change, not the change.
    pub void: bool,
    /// Everyone it moved, by Resident id: also who went along with their
    /// Family, and who changed Family inside one Hamlet, which no column shows.
    pub movements: Vec<Movement>,
}

/// Someone before and after a change, as they were counted at that point.
/// `None` is not in the Village. Their sex and citizenship can differ from what
/// is recorded today, see [`Person`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Movement {
    pub resident: ResidentId,
    pub before: Option<Counted>,
    pub after: Option<Counted>,
}

/// The facts contradict each other, so no recap can be computed from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Inconsistent {
    #[error("change {} does not find resident {} where it expects them", .0.0, .1.0)]
    Resident(ChangeId, ResidentId),
    #[error("change {} does not find family {} where it expects it", .0.0, .1.0)]
    Family(ChangeId, FamilyId),
    #[error("nothing is recorded about resident {}", .0.0)]
    Unknown(ResidentId),
}

/// Every month from the first open one to `until`, or to the last one with a
/// change if that is later. None when the first open month lies after `until`
/// and counts nothing yet.
///
/// # Errors
/// Fails when the facts contradict each other.
pub fn recap(facts: &Facts, until: Month) -> Result<Vec<MonthRecap>, Inconsistent> {
    let steps = steps(facts);
    let corrections = corrections(facts)?;
    let counting = steps.keys().chain(corrections.keys()).copied();
    let last = counting.fold(until, Month::max);
    let mut replay = Replay {
        people: facts.book.clone(),
        hamlets: opening_hamlets(facts, &steps),
        now: &facts.people,
    };

    let mut months = Vec::new();
    let mut month = facts.first_open;
    while month <= last {
        let mut tally = Tally::default();
        for (hamlet, opening) in balances(&replay.people) {
            tally.row(hamlet).opening = opening;
        }
        let steps = steps.get(&month).map_or(&[][..], Vec::as_slice);
        let mut changes = Vec::new();
        for step in steps {
            let movements = replay.apply(step)?;
            for movement in &movements {
                tally.count(step, movement);
            }
            changes.push(CountedChange {
                id: step.change.id,
                void: step.void,
                movements,
            });
        }
        for resident in corrections.get(&month).into_iter().flatten() {
            if let Some((before, after)) = replay.correct(*resident, month)? {
                tally.count_correction(before, after);
            }
        }
        for (hamlet, closing) in balances(&replay.people) {
            tally.row(hamlet).closing = closing;
        }
        months.push(MonthRecap {
            month,
            rows: tally.into_rows(),
            changes,
            people: replay.people.clone(),
        });
        month = month.next();
    }
    Ok(months)
}

/// One thing that a month counts: a change, or the void of one.
struct Step<'a> {
    seq: i64,
    change: &'a Change,
    void: bool,
    /// The change happened before the month that counts it.
    late: bool,
}

impl Step<'_> {
    /// Who changes Family, with the Family before and after. Whoever stays in
    /// theirs is left out: they may since have left it in an earlier month.
    fn people(
        &self,
    ) -> impl Iterator<Item = (ResidentId, Option<FamilyId>, Option<FamilyId>)> + '_ {
        let people = self.change.people.iter().copied();
        people
            .filter(|(_, before, after)| before != after)
            .map(|(id, before, after)| {
                if self.void {
                    (id, after, before)
                } else {
                    (id, before, after)
                }
            })
    }

    /// The Families that change RT, with the Hamlet before and after.
    fn families(&self) -> impl Iterator<Item = (FamilyId, Uuid, Uuid)> + '_ {
        let families = self.change.families.iter().copied();
        families.map(|(id, before, after)| {
            if self.void {
                (id, after, before)
            } else {
                (id, before, after)
            }
        })
    }

    /// What the change did to someone whom this step brings into the Village
    /// or takes out of it. A void does the opposite of its change.
    fn event(&self, enters: bool) -> Event {
        Event::of(self.change.kind, enters != self.void)
    }
}

/// What the open months count, each in the order in which it was recorded. A
/// change counts in the month of its date, but in no stored one. A void counts
/// only when a stored month counted the change; otherwise neither does.
fn steps(facts: &Facts) -> BTreeMap<Month, Vec<Step<'_>>> {
    let mut steps: BTreeMap<Month, Vec<Step<'_>>> = BTreeMap::new();
    for change in &facts.changes {
        let happened_in = Month::of(change.happened_on);
        let (month, seq, void) = match (change.counted_in, change.void) {
            (None, None) => (happened_in.max(facts.first_open), change.seq, false),
            (
                Some(_),
                Some(Void {
                    seq,
                    counted_in: None,
                }),
            ) => (facts.first_open, seq, true),
            _ => continue,
        };
        steps.entry(month).or_default().push(Step {
            seq,
            change,
            void,
            late: happened_in < month,
        });
    }
    for steps in steps.values_mut() {
        steps.sort_by_key(|step| step.seq);
    }
    steps
}

/// Those whom the book counts under a sex or citizenship that was corrected
/// since, by the month in which that counts. Someone is in two months when the
/// two were corrected in different ones. One without a date comes from the void of
/// a return, which put back what was recorded before it, and counts in the first
/// open month as a void does.
fn corrections(facts: &Facts) -> Result<BTreeMap<Month, BTreeSet<ResidentId>>, Inconsistent> {
    let mut corrections: BTreeMap<Month, BTreeSet<ResidentId>> = BTreeMap::new();
    for (id, counted) in &facts.book {
        let now = facts.people.get(id).ok_or(Inconsistent::Unknown(*id))?;
        for (differs, on) in [
            (counted.sex != now.sex, now.sex_corrected_on),
            (
                counted.citizenship != now.citizenship,
                now.citizenship_corrected_on,
            ),
        ] {
            if differs {
                let month = on.map_or(facts.first_open, Month::of).max(facts.first_open);
                corrections.entry(month).or_default().insert(*id);
            }
        }
    }
    Ok(corrections)
}

/// Where each Family was at the end of the last stored month: as the book has
/// it, and for one with nobody in it, back from where it is now.
fn opening_hamlets(
    facts: &Facts,
    steps: &BTreeMap<Month, Vec<Step<'_>>>,
) -> HashMap<FamilyId, Uuid> {
    let mut hamlets = facts.family_hamlets.clone();
    for step in steps.values().flatten().rev() {
        hamlets.extend(step.families().map(|(id, before, _)| (id, before)));
    }
    hamlets.extend(facts.book.values().map(|one| (one.family, one.hamlet)));
    hamlets
}

/// The Village at one point of the replay.
struct Replay<'a> {
    people: BTreeMap<ResidentId, Counted>,
    /// Where each Family is, also one with nobody in it.
    hamlets: HashMap<FamilyId, Uuid>,
    /// What is recorded today.
    now: &'a HashMap<ResidentId, Person>,
}

impl Replay<'_> {
    /// Do one step. Returns everyone it touches.
    fn apply(&mut self, step: &Step<'_>) -> Result<Vec<Movement>, Inconsistent> {
        let mut moved = HashSet::new();
        for (id, before, after) in step.families() {
            if self.hamlets.insert(id, after) != Some(before) {
                return Err(Inconsistent::Family(step.change.id, id));
            }
            if before != after {
                moved.insert(id);
            }
        }

        // Whoever is in a Family that moved goes with it, unless the step
        // says where they go.
        let mut touched: BTreeMap<ResidentId, Option<FamilyId>> = BTreeMap::new();
        if !moved.is_empty() {
            let with_them = self.people.iter();
            touched.extend(
                with_them
                    .filter(|(_, person)| moved.contains(&person.family))
                    .map(|(id, person)| (*id, Some(person.family))),
            );
        }
        for (id, before, after) in step.people() {
            if self.people.get(&id).map(|person| person.family) != before {
                return Err(Inconsistent::Resident(step.change.id, id));
            }
            touched.insert(id, after);
        }

        let mut movements = Vec::new();
        for (id, family) in touched {
            let before = self.people.remove(&id);
            let after = match family {
                Some(family) => Some(self.placed(step, id, before, family)?),
                None => None,
            };
            if let Some(after) = after {
                self.people.insert(id, after);
            }
            movements.push(Movement {
                resident: id,
                before,
                after,
            });
        }
        Ok(movements)
    }

    /// Someone in `family`, at the point where that is now. Who was in the
    /// Village keeps the sex and citizenship they were counted under; who
    /// enters it has those of today.
    fn placed(
        &self,
        step: &Step<'_>,
        id: ResidentId,
        before: Option<Counted>,
        family: FamilyId,
    ) -> Result<Counted, Inconsistent> {
        let (sex, citizenship) = if let Some(before) = before {
            (before.sex, before.citizenship)
        } else {
            let now = self.now.get(&id).ok_or(Inconsistent::Unknown(id))?;
            (now.sex, now.citizenship)
        };
        let hamlet = self.hamlets.get(&family);
        Ok(Counted {
            family,
            hamlet: *hamlet.ok_or(Inconsistent::Family(step.change.id, family))?,
            sex,
            citizenship,
        })
    }

    /// Count someone under what was corrected up to `month`. Returns them before
    /// and after, unless they are gone or came back under what is recorded
    /// today.
    fn correct(
        &mut self,
        id: ResidentId,
        month: Month,
    ) -> Result<Option<(Counted, Counted)>, Inconsistent> {
        let now = self.now.get(&id).ok_or(Inconsistent::Unknown(id))?;
        let Some(person) = self.people.get_mut(&id) else {
            return Ok(None);
        };
        let before = *person;
        let corrected = |on: Option<Date>| on.is_none_or(|on| Month::of(on) <= month);
        if corrected(now.sex_corrected_on) {
            person.sex = now.sex;
        }
        if corrected(now.citizenship_corrected_on) {
            person.citizenship = now.citizenship;
        }
        Ok((before != *person).then_some((before, *person)))
    }
}

/// The rows of one month while it is counted.
#[derive(Default)]
struct Tally {
    rows: BTreeMap<Uuid, Row>,
    notes: BTreeMap<(Uuid, What), i64>,
    /// Who left in this month, as they were counted then.
    gone: HashMap<ResidentId, Counted>,
}

impl Tally {
    fn row(&mut self, hamlet: Uuid) -> &mut Row {
        self.rows.entry(hamlet).or_default()
    }

    fn note(&mut self, hamlet: Uuid, what: What) {
        *self.notes.entry((hamlet, what)).or_default() += 1;
    }

    /// Count what a step did to one person.
    fn count(&mut self, step: &Step<'_>, movement: &Movement) {
        match (movement.before, movement.after) {
            (Some(before), Some(after)) => {
                if before.hamlet != after.hamlet {
                    self.count_move(step, before, after);
                }
            }
            (None, Some(person)) => {
                let row = self.row(person.hamlet);
                let column = match step.change.kind {
                    ChangeKind::Birth if !step.void => &mut row.born,
                    _ => &mut row.arrived,
                };
                column.add(&person);
                self.note_event(step, person.hamlet, step.event(true));
                // They come back as recorded now, which may show a correction.
                if let Some(before) = self.gone.remove(&movement.resident) {
                    self.note_correction(before, person);
                }
            }
            (Some(person), None) => {
                let row = self.row(person.hamlet);
                let column = match step.change.kind {
                    ChangeKind::Death if !step.void => &mut row.died,
                    _ => &mut row.left,
                };
                column.add(&person);
                self.note_event(step, person.hamlet, step.event(false));
                self.gone.insert(movement.resident, person);
            }
            (None, None) => {}
        }
    }

    /// An ordinary event of the month needs no note.
    fn note_event(&mut self, step: &Step<'_>, hamlet: Uuid, event: Event) {
        let on = step.change.happened_on;
        if step.void {
            self.note(hamlet, What::Voided { event, on });
            return;
        }
        if step.late {
            self.note(hamlet, What::Late { event, on });
        }
        if step.change.record_correction {
            self.note(hamlet, What::RecordCorrection);
        }
    }

    fn count_move(&mut self, step: &Step<'_>, before: Counted, after: Counted) {
        self.row(before.hamlet).left.add(&before);
        self.row(after.hamlet).arrived.add(&after);
        let on = step.change.happened_on;
        // A void names the move it takes back, which went the other way.
        let (from, to) = if step.void {
            (after.hamlet, before.hamlet)
        } else {
            (before.hamlet, after.hamlet)
        };
        for (row, direction, hamlet) in [(from, Direction::To, to), (to, Direction::From, from)] {
            let what = if step.void {
                What::MoveVoided {
                    direction,
                    hamlet,
                    on,
                }
            } else {
                What::Moved {
                    direction,
                    hamlet,
                    late: step.late.then_some(on),
                }
            };
            self.note(row, what);
        }
    }

    fn count_correction(&mut self, before: Counted, after: Counted) {
        let row = self.row(before.hamlet);
        row.left.add(&before);
        row.arrived.add(&after);
        self.note_correction(before, after);
    }

    /// Tell what was corrected, if anything, in the row that counts someone
    /// under it from now on.
    fn note_correction(&mut self, before: Counted, after: Counted) {
        let correction = match (
            before.sex != after.sex,
            before.citizenship != after.citizenship,
        ) {
            (true, true) => Correction::Both,
            (true, false) => Correction::Sex,
            (false, true) => Correction::Citizenship,
            (false, false) => return,
        };
        self.note(after.hamlet, What::Corrected(correction));
    }

    fn into_rows(mut self) -> BTreeMap<Uuid, Row> {
        for ((hamlet, what), people) in std::mem::take(&mut self.notes) {
            self.row(hamlet).notes.push(Note { people, what });
        }
        self.rows
    }
}

impl Four {
    #[must_use]
    pub const fn sum(&self) -> i64 {
        self.wna_l + self.wna_p + self.wni_l + self.wni_p
    }

    fn add(&mut self, person: &Counted) {
        let column = match (person.citizenship, person.sex) {
            (Citizenship::Wna, Sex::Male) => &mut self.wna_l,
            (Citizenship::Wna, Sex::Female) => &mut self.wna_p,
            (Citizenship::Wni, Sex::Male) => &mut self.wni_l,
            (Citizenship::Wni, Sex::Female) => &mut self.wni_p,
        };
        *column += 1;
    }
}

/// How many live in each Hamlet where someone does.
fn balances(people: &BTreeMap<ResidentId, Counted>) -> BTreeMap<Uuid, Balance> {
    let mut balances: BTreeMap<Uuid, Balance> = BTreeMap::new();
    let mut families = HashSet::new();
    for person in people.values() {
        let balance = balances.entry(person.hamlet).or_default();
        balance.people.add(person);
        // A Family is in one Hamlet.
        if families.insert(person.family) {
            balance.families += 1;
        }
    }
    balances
}
