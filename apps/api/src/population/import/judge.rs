//! What happens to each Family of a file: taken over, left alone because it is
//! recorded already, or refused, with a line for everything that is wrong
//! (D-79). It knows neither the layout nor writes anything.

use std::collections::{BTreeMap, HashSet};

use time::Date;

use super::{
    DraftMember, FamilyDraft, ImportCode, ImportLine, RefusedFamily, UnknownWord, WordList,
    group::{Group, Holders, Numbers, card_of, groups, is_temporary, twins},
    region::{Choices, Region, Rt, Spot, place_text, rw_word, said},
    sheet::RawPerson,
    stored::Stored,
    words::{normalise, sex},
};
use crate::{
    FieldError,
    ids::RegionUnitId,
    population::{
        families::{
            FamilyFields, Member, Person,
            check::{
                ADDRESS_MAX, MEMBERS_MAX, NAME_MAX, NOTES_MAX, check_head, free_text,
                typed_birth_date,
            },
        },
        lists::{Citizenship, Education, MaritalStatus, Relationship, Religion},
        numbers::{Number16, mismatch},
    },
};

/// A Family that is ready to be recorded.
pub(super) struct NewFamily {
    pub(super) card: FamilyFields,
    pub(super) members: Vec<Member>,
}

/// What becomes of the Families of a file.
#[derive(Default)]
pub(super) struct Judged {
    /// In the file, each once.
    pub(super) people: usize,
    pub(super) ready: Vec<NewFamily>,
    pub(super) already_recorded: usize,
    pub(super) words: Vec<UnknownWord>,
    pub(super) notes: Vec<ImportLine>,
    pub(super) refused: Vec<RefusedFamily>,
}

/// One person, as far as the file is understood.
pub(super) struct Found<'a> {
    raw: &'a RawPerson,
    /// Only one that is this person's.
    pub(super) nik: Option<Number16>,
    pub(super) birth_date: Option<Date>,
    pub(super) draft: DraftMember,
    /// What refuses the Family.
    problems: Vec<ImportCode>,
    notes: Vec<ImportCode>,
    /// The words that nobody matched.
    words: Vec<(WordList, &'a str)>,
    /// Another row of the file may be the same person, by name and birth date.
    maybe_again: bool,
}

/// Something to say about a row.
fn line(raw: &RawPerson, code: ImportCode) -> ImportLine {
    ImportLine {
        row: raw.row,
        name: said(raw.name.as_deref()).map(str::to_owned),
        code,
    }
}

impl Found<'_> {
    pub(super) fn is_head(&self) -> bool {
        self.draft.relationship == Some(Relationship::Head)
    }

    /// The name as names are compared.
    pub(super) fn name(&self) -> String {
        normalise(self.draft.name.as_deref().unwrap_or_default())
    }

    fn lines<'a>(&'a self, codes: &'a [ImportCode]) -> impl Iterator<Item = ImportLine> {
        codes.iter().map(|code| line(self.raw, *code))
    }

    /// The person to record. `None` without what every person needs.
    fn member(&self) -> Option<Member> {
        let draft = &self.draft;
        Some(Member {
            id: None,
            person: Person {
                nik: self.nik.clone(),
                name: draft.name.clone()?,
                sex: draft.sex?,
                relationship: draft.relationship?,
                birth_date: self.birth_date,
                birth_place: draft.birth_place.clone(),
                citizenship: draft.citizenship,
                religion: draft.religion,
                education: draft.education,
                occupation: draft.occupation,
                marital_status: draft.marital_status,
                reads: draft.reads,
                father_name: draft.father_name.clone(),
                mother_name: draft.mother_name.clone(),
                notes: draft.notes.clone(),
            },
        })
    }
}

/// Apply a rule of the family form. What it refuses is left out, and `code`
/// says why.
fn by_rule<T>(
    rule: impl FnOnce(&mut Vec<FieldError>) -> Option<T>,
    code: impl Fn(&str) -> ImportCode,
) -> Result<Option<T>, ImportCode> {
    let mut errors = Vec::new();
    let value = rule(&mut errors);
    match errors.first() {
        None => Ok(value),
        Some(error) => Err(code(&error.code)),
    }
}

/// A text that the form would take.
fn text(raw: Option<&str>, max: usize) -> Result<Option<String>, ImportCode> {
    by_rule(
        |errors| free_text("", said(raw).map(str::to_owned), max, errors),
        |code| match code {
            "text_too_long" => ImportCode::TextTooLong,
            _ => ImportCode::NumberInText,
        },
    )
}

/// Leave out what a rule refused and keep the reason.
fn or_note<T>(value: Result<Option<T>, ImportCode>, notes: &mut Vec<ImportCode>) -> Option<T> {
    value.unwrap_or_else(|code| {
        notes.push(code);
        None
    })
}

struct Judge<'a> {
    region: &'a Region,
    choices: &'a Choices,
    stored: &'a Stored,
    today: Date,
    numbers: Numbers<'a>,
}

/// One Family of the file, before anything is decided about it.
struct Household<'a> {
    group: Group<'a>,
    /// Each person of the group.
    people: Vec<Found<'a>>,
    home: Home<'a>,
    card_number: Option<Number16>,
    /// The file has a Family with the same head again.
    twice: bool,
}

impl Household<'_> {
    fn head(&self) -> Option<&Found<'_>> {
        self.people.iter().find(|person| person.is_head())
    }
}

/// The place of a Family, and what the file has wrong about it.
struct Home<'a> {
    /// The RT that all its rows lead to.
    rt: Option<&'a Rt>,
    /// Every place the file names, for a person to read.
    text: String,
    problem: Option<ImportLine>,
    /// It names another Hamlet than the one its RW lies in.
    elsewhere: Option<ImportLine>,
}

/// Decide about every Family of a file.
pub(super) fn judge(
    people: &[RawPerson],
    region: &Region,
    choices: &Choices,
    stored: &Stored,
    today: Date,
) -> Judged {
    let groups = groups(people, |person| {
        let text = person.relationship.as_deref().unwrap_or_default();
        choices
            .meaning(region, WordList::Relationship, text)
            .unwrap_or_else(|| normalise(text))
    });
    let judge = Judge {
        region,
        choices,
        stored,
        today,
        numbers: Numbers::of(&groups),
    };
    let mut households: Vec<Household> = groups
        .into_iter()
        .map(|group| judge.household(group))
        .collect();
    // Two unknown birth dates say nothing.
    let twice = twins(households.iter().enumerate().filter_map(|(at, household)| {
        let head = household.head()?;
        let key = (
            household.home.rt?.place.rt_id,
            head.name(),
            head.birth_date?,
        );
        Some((at, key, head.nik.clone()))
    }));

    let everyone = households.iter().enumerate().flat_map(|(at, household)| {
        let people = household.people.iter().enumerate();
        people.filter_map(move |(place, person)| {
            let key = (person.name(), person.birth_date?);
            Some(((at, place), key, person.nik.clone()))
        })
    });
    let again = twins(everyone);
    for at in twice {
        households[at].twice = true;
    }
    for (at, place) in again {
        households[at].people[place].maybe_again = true;
    }

    let mut judged = Judged::default();
    let mut words = BTreeMap::new();
    for household in households {
        judged.people += household.people.len();
        judge.decide(household, &mut judged, &mut words);
    }
    judged.words = words.into_values().collect();
    judged
}

impl<'a> Judge<'a> {
    /// The value of a word, or `None` with the word added to `unmatched`.
    fn word(
        &self,
        list: WordList,
        text: Option<&'a str>,
        unmatched: &mut Vec<(WordList, &'a str)>,
    ) -> Option<String> {
        let text = said(text)?;
        let value = self.choices.meaning(self.region, list, text);
        if value.is_none() {
            unmatched.push((list, text));
        }
        value
    }

    /// A NIK that is this person's, or why the file's is not. One that is
    /// recorded already says so before anything else does.
    fn nik(&self, raw: &str, person: &RawPerson) -> Result<Number16, ImportCode> {
        if is_temporary(raw) {
            return Err(ImportCode::NikTemporary);
        }
        let nik = Number16::parse(raw).ok_or(ImportCode::NikDigits)?;
        if self.stored.has_nik(raw) {
            return Ok(nik);
        }
        if self.numbers.is_card(raw) {
            return Err(ImportCode::NikIsCardNumber);
        }
        match self.numbers.holders(raw, person) {
            Holders::One => Ok(nik),
            Holders::SamePerson => Err(ImportCode::PersonTwice),
            Holders::Others => Err(ImportCode::NikTwice),
        }
    }

    fn person(&self, raw: &'a RawPerson) -> Found<'a> {
        let (mut problems, mut notes, mut words) = (Vec::new(), Vec::new(), Vec::new());
        let name = match text(raw.name.as_deref(), NAME_MAX) {
            Ok(Some(name)) => Some(name),
            Ok(None) => {
                problems.push(ImportCode::NameMissing);
                None
            }
            // Kept for the User to put right.
            Err(code) => {
                problems.push(code);
                raw.name.clone()
            }
        };
        let sex = said(raw.sex.as_deref()).and_then(sex);
        if sex.is_none() {
            problems.push(ImportCode::SexUnknown);
        }
        let relationship = self
            .word(
                WordList::Relationship,
                raw.relationship.as_deref(),
                &mut words,
            )
            .and_then(|word| Relationship::from_word(&word));
        if relationship.is_none() {
            problems.push(ImportCode::RelationshipUnknown);
        }

        if raw.unreadable {
            notes.push(ImportCode::CellUnreadable);
        }
        let mut nik = raw.nik.as_deref().map(|nik| self.nik(nik, raw)).transpose();
        if nik == Err(ImportCode::PersonTwice) {
            problems.push(ImportCode::PersonTwice);
            nik = Ok(raw.nik.as_deref().and_then(Number16::parse));
        }
        // Too few digits can be put right. A number that is someone else's, or
        // may be, is better typed again.
        let nik_to_type = match nik {
            Ok(_) | Err(ImportCode::NikDigits) => raw.nik.clone(),
            Err(_) => None,
        };
        let nik = or_note(nik, &mut notes);
        if said(raw.birth_date.as_deref()).is_none() {
            notes.push(ImportCode::BirthDateMissing);
        }
        let birth_date = or_note(
            by_rule(
                |errors| typed_birth_date("", said(raw.birth_date.as_deref()), self.today, errors),
                |code| match code {
                    "birth_date_future" => ImportCode::BirthDateFuture,
                    _ => ImportCode::BirthDateUnreadable,
                },
            ),
            &mut notes,
        );
        if let (Some(nik), Some(sex)) = (&nik, sex) {
            let differs = mismatch(nik, birth_date, sex);
            if differs.birth_date {
                notes.push(ImportCode::NikBirthDate);
            }
            if differs.sex {
                notes.push(ImportCode::NikSex);
            }
        }
        let mut word = |list, text| self.word(list, text, &mut words);
        let draft = DraftMember {
            nik: nik_to_type,
            name,
            sex,
            relationship,
            birth_date: said(raw.birth_date.as_deref()).map(str::to_owned),
            religion: word(WordList::Religion, raw.religion.as_deref())
                .and_then(|word| Religion::from_word(&word)),
            education: word(WordList::Education, raw.education.as_deref())
                .and_then(|word| Education::from_word(&word)),
            occupation: word(WordList::Occupation, raw.occupation.as_deref())
                .and_then(|word| word.parse().ok()),
            marital_status: word(WordList::MaritalStatus, raw.marital_status.as_deref())
                .and_then(|word| MaritalStatus::from_word(&word)),
            citizenship: word(WordList::Citizenship, raw.citizenship.as_deref())
                .and_then(|word| Citizenship::from_word(&word)),
            birth_place: or_note(text(raw.birth_place.as_deref(), NAME_MAX), &mut notes),
            // No file has it.
            reads: None,
            father_name: or_note(text(raw.father_name.as_deref(), NAME_MAX), &mut notes),
            mother_name: or_note(text(raw.mother_name.as_deref(), NAME_MAX), &mut notes),
            notes: or_note(text(raw.notes.as_deref(), NOTES_MAX), &mut notes),
        };
        Found {
            raw,
            nik,
            birth_date,
            draft,
            problems,
            notes,
            words,
            maybe_again: false,
        }
    }

    fn household(&self, group: Group<'a>) -> Household<'a> {
        Household {
            people: group.people.iter().map(|raw| self.person(raw)).collect(),
            home: self.home(&group.rows),
            card_number: card_of(group.rows[0])
                .filter(|card| !is_temporary(card))
                .and_then(Number16::parse),
            group,
            twice: false,
        }
    }

    /// Where the rows of a Family say that it lives.
    fn home(&self, rows: &[&'a RawPerson]) -> Home<'a> {
        let mut spots = HashSet::new();
        // The first row of each place.
        let firsts: Vec<usize> = (0..rows.len())
            .filter(|&at| {
                let place = &rows[at].place;
                let spot = self.region.spot(place, self.choices);
                spots.insert((spot, self.region.apart(place, self.choices)))
            })
            .collect();
        let spot = self.region.spot(&rows[0].place, self.choices);
        let rt = (firsts.len() == 1)
            .then(|| self.region.rts.get(&spot))
            .flatten();
        let problem = match (firsts.get(1), rt) {
            (Some(&other), _) => Some(line(rows[other], ImportCode::TwoPlaces)),
            (None, Some(rt)) => (!rt.active).then(|| line(rows[0], ImportCode::RtInactive)),
            (None, None) if matches!(spot, Spot::Unmatched(..)) => {
                let code = if self.choices.names_no_hamlet {
                    ImportCode::HamletNeeded
                } else {
                    ImportCode::HamletUnknown
                };
                Some(line(rows[0], code))
            }
            (None, None) => Some(line(rows[0], ImportCode::RtUnknown)),
        };
        // The RW led to the place, so the Hamlet's name is only compared.
        let elsewhere = rt.filter(|_| self.region.has_rw).and_then(|rt| {
            rows.iter()
                .find(|raw| self.region.contradicts(&raw.place, rt, self.choices))
                .map(|raw| line(raw, ImportCode::HamletDiffers))
        });
        let places: Vec<String> = firsts
            .iter()
            .map(|&at| place_text(&rows[at].place))
            .collect();
        Home {
            rt,
            text: places.join(" / "),
            problem,
            elsewhere,
        }
    }

    /// The members to record and what stops or marks them, once the Family is
    /// known not to be recorded.
    fn weigh(
        &self,
        household: &mut Household,
    ) -> (Option<Vec<Member>>, Vec<ImportLine>, Vec<ImportLine>) {
        let Household {
            group,
            people,
            home,
            card_number,
            twice,
        } = household;
        let first = |code| line(group.rows[0], code);
        // Only its head tells such a Family, and a Hamlet chosen otherwise, or
        // a move, has it in another RT than the recorded one.
        let unnumbered = card_number.is_none() && people.iter().all(|person| person.nik.is_none());
        let mut problems: Vec<ImportLine> = home.problem.take().into_iter().collect();
        let mut notes: Vec<ImportLine> = home.elsewhere.take().into_iter().collect();
        if *twice {
            problems.push(first(ImportCode::FamilyTwice));
        }
        if people.len() > MEMBERS_MAX {
            problems.push(first(ImportCode::TooManyMembers));
        }
        // Nobody can tell who the head is while a relationship is missing.
        let members: Option<Vec<Member>> = people.iter().map(Found::member).collect();
        if let Some(members) = &members {
            let heads = by_rule(
                |errors| {
                    check_head(members, &[], errors);
                    None::<()>
                },
                |code| match code {
                    "head_twice" => ImportCode::HeadTwice,
                    _ => ImportCode::HeadMissing,
                },
            );
            problems.extend(heads.err().map(first));
        }
        // The whole Family may be there again, so nobody of it is told apart.
        let mut suspected = *twice;
        let mut maybe = Vec::new();
        for person in people.iter() {
            problems.extend(person.lines(&person.problems));
            let nik = person.nik.as_ref().map(Number16::as_str);
            if nik.is_some_and(|nik| self.stored.has_nik(nik)) {
                problems.push(line(person.raw, ImportCode::NikRecorded));
            } else if person.is_head()
                && (home
                    .rt
                    .is_some_and(|rt| self.stored.may_hold(person, rt.place.rt_id))
                    || (unnumbered && self.stored.may_hold_anywhere(person)))
            {
                problems.push(line(person.raw, ImportCode::HeadRecorded));
                suspected = true;
            } else if !person.problems.contains(&ImportCode::PersonTwice)
                && (person.maybe_again || self.stored.may_have(person))
            {
                maybe.push(line(person.raw, ImportCode::SamePersonMaybe));
            }
            notes.extend(person.lines(&person.notes));
        }
        if !suspected {
            notes.append(&mut maybe);
        }
        let repeated = group.repeated.iter();
        notes.extend(repeated.map(|raw| line(raw, ImportCode::RowRepeated)));
        (members, problems, notes)
    }

    /// Count the words that nobody matched, each once.
    fn count_words(&self, people: &[Found], words: &mut BTreeMap<(WordList, String), UnknownWord>) {
        for person in people {
            let place = &person.raw.place;
            // A file without Hamlets is asked which one each of its RWs is in.
            let hamlet = (!self.region.has_rw && self.region.hamlet(place, self.choices).is_none())
                .then(|| match said(place.hamlet.as_deref()) {
                    Some(text) => Some((text.to_owned(), false)),
                    None => self.choices.names_no_hamlet.then(|| (rw_word(place), true)),
                })
                .flatten()
                .map(|(text, names_rw)| (WordList::Hamlet, text, names_rw));
            let own = person
                .words
                .iter()
                .map(|&(list, text)| (list, text.to_owned(), false));
            for (list, text, names_rw) in own.chain(hamlet) {
                let suggested = || match list {
                    WordList::Hamlet if !names_rw => self.region.hamlets.suggest(&text),
                    _ => None,
                };
                words
                    .entry((list, self.region.key(list, &text)))
                    .or_insert_with(|| UnknownWord {
                        list,
                        suggested: suggested().map(|hamlet| hamlet.to_string()),
                        text: text.clone(),
                        people: 0,
                        names_rw,
                    })
                    .people += 1;
            }
        }
    }

    fn decide(
        &self,
        mut household: Household,
        judged: &mut Judged,
        words: &mut BTreeMap<(WordList, String), UnknownWord>,
    ) {
        let rt = household.home.rt;
        let recorded = self.stored.holds(
            household.card_number.as_ref(),
            &household.people,
            rt.map(|rt| rt.place.rt_id),
        );
        if recorded {
            judged.already_recorded += 1;
            return;
        }
        self.count_words(&household.people, words);

        let (members, mut problems, mut notes) = self.weigh(&mut household);
        let rows = &household.group.rows;
        let written_card = card_of(rows[0]);
        let mut left_out = Vec::new();
        if written_card.is_some_and(is_temporary) {
            left_out.push(ImportCode::CardNumberTemporary);
        } else if written_card.is_some() && household.card_number.is_none() {
            left_out.push(ImportCode::CardNumberDigits);
        }
        let address = rows.iter().find_map(|raw| said(raw.address.as_deref()));
        let address = or_note(text(address, ADDRESS_MAX), &mut left_out);
        let left_out = left_out.into_iter().map(|code| line(rows[0], code));
        notes.splice(0..0, left_out);

        let rt_id = rt
            .filter(|rt| rt.active)
            .map(|rt| RegionUnitId(rt.place.rt_id));
        match (rt_id, members) {
            (Some(rt_id), Some(members)) if problems.is_empty() => {
                judged.notes.append(&mut notes);
                judged.ready.push(NewFamily {
                    card: FamilyFields {
                        rt_id,
                        card_number: household.card_number,
                        address,
                    },
                    members,
                });
            }
            _ => {
                problems.append(&mut notes);
                judged.refused.push(RefusedFamily {
                    row: rows[0].row,
                    head_name: household
                        .head()
                        .and_then(|head| head.draft.name.clone())
                        .or_else(|| said(rows[0].head_name.as_deref()).map(str::to_owned)),
                    place: household.home.text,
                    problems,
                    draft: FamilyDraft {
                        rt_id,
                        card_number: written_card
                            .filter(|card| !is_temporary(card))
                            .map(str::to_owned),
                        address,
                        members: household
                            .people
                            .into_iter()
                            .map(|person| person.draft)
                            .collect(),
                    },
                });
            }
        }
    }
}
