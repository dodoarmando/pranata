//! What happens to each Family of a file: taken over, left alone because it is
//! recorded already, or refused, with a line for everything that is wrong
//! (D-79). It knows neither the layout nor writes anything.

use std::collections::{BTreeMap, HashMap, HashSet};

use anyhow::Context;
use sqlx::PgConnection;
use time::Date;
use uuid::Uuid;

use super::{
    Choice, DraftMember, FamilyDraft, ImportCode, ImportLine, RefusedFamily, UnknownWord, WordList,
    sheet::{RawPerson, RawPlace},
    words::{HamletNames, is_value, known, normalise, sex},
};
use crate::{
    ApiError, FieldError,
    ids::RegionUnitId,
    population::{
        Place,
        families::{
            FamilyFields, Member, Person,
            check::{
                ADDRESS_MAX, MEMBERS_MAX, NAME_MAX, NOTES_MAX, check_head, free_text,
                typed_birth_date,
            },
        },
        lists::{Citizenship, Education, MaritalStatus, Relationship, Religion},
        numbers::{Number16, mismatch},
        places,
    },
    writes::invalid,
};

/// What a text says. A dash or a dot in its place says nothing.
fn said(text: Option<&str>) -> Option<&str> {
    text.filter(|text| text.contains(char::is_alphanumeric))
}

/// The number of an RT or RW, however it is written: "3", "003" or "RT 003".
fn region_number(text: Option<&str>) -> Option<i16> {
    text?
        .trim_start_matches(|c: char| !c.is_ascii_digit())
        .parse()
        .ok()
}

/// What a row's place comes to. Two rows of a Family with two of them live
/// apart.
#[derive(PartialEq, Eq, Hash)]
enum Spot {
    /// The RW and the RT, in a Village with RWs.
    Rw(Option<i16>, Option<i16>),
    /// The Hamlet and the RT, in one without.
    Hamlet(Uuid, Option<i16>),
    /// A Hamlet that nobody matched yet.
    Unmatched(String, Option<i16>),
}

struct Rt {
    place: Place,
    active: bool,
}

/// The region tree, found by what a file says of it.
pub(super) struct Region {
    has_rw: bool,
    hamlets: HamletNames<Uuid>,
    hamlet_ids: HashSet<Uuid>,
    rts: HashMap<Spot, Rt>,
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
    fn key(&self, list: WordList, text: &str) -> String {
        if list == WordList::Hamlet {
            self.hamlets.bare(text)
        } else {
            normalise(text)
        }
    }

    fn hamlet(&self, place: &RawPlace, choices: &Choices) -> Option<Uuid> {
        let text = said(place.hamlet.as_deref())?;
        choices
            .value(self, WordList::Hamlet, text)
            .and_then(|id| id.parse().ok())
            .or_else(|| self.hamlets.find(text))
    }

    fn spot(&self, place: &RawPlace, choices: &Choices) -> Spot {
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
pub(super) struct Choices(HashMap<(WordList, String), String>);

impl Choices {
    /// # Errors
    /// 422 `validation_failed` when a value is not of its list.
    pub(super) fn new(choices: Vec<Choice>, region: &Region) -> Result<Self, ApiError> {
        choices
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
            .collect::<Result<_, _>>()
            .map(Self)
    }

    fn value(&self, region: &Region, list: WordList, text: &str) -> Option<&str> {
        self.0
            .get(&(list, region.key(list, text)))
            .map(String::as_str)
    }
}

/// A head recorded in an RT.
struct StoredHead {
    birth_date: Option<Date>,
    has_nik: bool,
}

/// What is recorded already of the people in a file.
pub(super) struct Stored {
    cards: HashSet<String>,
    /// The Family of each NIK.
    niks: HashMap<String, Uuid>,
    /// By RT and normalised name.
    heads: HashMap<(Uuid, String), Vec<StoredHead>>,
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
        let niks = sqlx::query!(
            r#"SELECT nik AS "nik!", family_id FROM residents WHERE nik = ANY($1)"#,
            &niks
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for the NIKs")?;
        let mut heads: HashMap<_, Vec<_>> = HashMap::new();
        for head in sqlx::query!(
            r#"SELECT f.rt_id, r.name, r.birth_date, r.nik IS NOT NULL AS "has_nik!"
               FROM residents r JOIN families f ON f.id = r.family_id
               WHERE r.relationship = 'head' AND r.state = 'active' AND f.rt_id = ANY($1)"#,
            rts
        )
        .fetch_all(conn)
        .await
        .context("reading the heads")?
        {
            heads
                .entry((head.rt_id, normalise(&head.name)))
                .or_default()
                .push(StoredHead {
                    birth_date: head.birth_date,
                    has_nik: head.has_nik,
                });
        }
        Ok(Self {
            cards: cards.into_iter().collect(),
            niks: niks
                .into_iter()
                .map(|row| (row.nik, row.family_id))
                .collect(),
            heads,
        })
    }

    /// The heads in `rt` with the name and the birth date of `person`. Two
    /// unknown birth dates are the same.
    fn namesakes(&self, rt: Uuid, person: &Found) -> impl Iterator<Item = &StoredHead> {
        let name = normalise(person.draft.name.as_deref().unwrap_or_default());
        let birth_date = person.birth_date;
        self.heads
            .get(&(rt, name))
            .into_iter()
            .flatten()
            .filter(move |head| head.birth_date == birth_date)
    }
}

/// A Family that is ready to be recorded.
pub(super) struct NewFamily {
    pub(super) card: FamilyFields,
    pub(super) members: Vec<Member>,
}

/// What becomes of the Families of a file.
#[derive(Default)]
pub(super) struct Judged {
    pub(super) ready: Vec<NewFamily>,
    pub(super) already_recorded: usize,
    pub(super) words: Vec<UnknownWord>,
    pub(super) notes: Vec<ImportLine>,
    pub(super) refused: Vec<RefusedFamily>,
}

/// One person, as far as the file is understood.
struct Found<'a> {
    raw: &'a RawPerson,
    /// Only one that may be stored.
    nik: Option<Number16>,
    birth_date: Option<Date>,
    draft: DraftMember,
    /// What refuses the Family.
    problems: Vec<ImportCode>,
    notes: Vec<ImportCode>,
    /// The words that nobody matched.
    words: Vec<(WordList, &'a str)>,
}

impl Found<'_> {
    fn is_head(&self) -> bool {
        self.draft.relationship == Some(Relationship::Head)
    }

    fn line(&self, code: ImportCode) -> ImportLine {
        ImportLine {
            row: self.raw.row,
            name: self.draft.name.clone(),
            code,
        }
    }

    fn lines<'a>(&'a self, codes: &'a [ImportCode]) -> impl Iterator<Item = ImportLine> {
        codes.iter().map(|code| self.line(*code))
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

/// The people of each Family, in the order of the file: those with the same
/// family card number as it is written, or without one, neighbours with the
/// same head, RW and RT.
fn families(people: &[RawPerson]) -> Vec<Vec<&RawPerson>> {
    let mut families: Vec<Vec<&RawPerson>> = Vec::new();
    let mut by_card: HashMap<&str, usize> = HashMap::new();
    let mut before: Option<&RawPerson> = None;
    for person in people {
        let place = |person: &RawPerson| {
            [&person.place.rw, &person.place.rt].map(|number| region_number(number.as_deref()))
        };
        let family = match (&person.card_number, before) {
            (Some(card), _) => by_card.get(card.as_str()).copied(),
            (None, Some(last))
                if last.card_number.is_none()
                    && last.head_name == person.head_name
                    && place(last) == place(person) =>
            {
                families.len().checked_sub(1)
            }
            _ => None,
        };
        let family = family.unwrap_or_else(|| {
            families.push(Vec::new());
            families.len() - 1
        });
        if let Some(card) = &person.card_number {
            by_card.insert(card, family);
        }
        families[family].push(person);
        before = Some(person);
    }
    families
}

/// A place as a person reads it: "RT 003 RW 001 MAWAR".
fn place_text(place: &RawPlace) -> String {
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

struct Judge<'a> {
    region: &'a Region,
    choices: &'a Choices,
    stored: &'a Stored,
    today: Date,
    /// The usable family card numbers in the file.
    cards: HashSet<&'a str>,
    /// How often each NIK stands in the file.
    niks: HashMap<&'a str, usize>,
}

/// The place of a Family, and what the file has wrong about it, each with the
/// index of the row that shows it.
struct Home<'a> {
    /// The RT that all its rows lead to.
    rt: Option<&'a Rt>,
    /// Every place the file names, for a person to read.
    text: String,
    problem: Option<(usize, ImportCode)>,
    /// It names another Hamlet than the one its RW lies in.
    elsewhere: Option<usize>,
}

/// Decide about every Family of a file.
pub(super) fn judge(
    people: &[RawPerson],
    region: &Region,
    choices: &Choices,
    stored: &Stored,
    today: Date,
) -> Judged {
    let numbers = |number: fn(&RawPerson) -> Option<&String>| {
        people
            .iter()
            .filter_map(number)
            .map(String::as_str)
            .filter(|number| Number16::parse(number).is_some())
    };
    let mut niks = HashMap::new();
    for nik in numbers(|person| person.nik.as_ref()) {
        *niks.entry(nik).or_default() += 1;
    }
    let judge = Judge {
        region,
        choices,
        stored,
        today,
        cards: numbers(|person| person.card_number.as_ref()).collect(),
        niks,
    };
    let mut judged = Judged::default();
    let mut words = BTreeMap::new();
    for rows in families(people) {
        judge.family(&rows, &mut judged, &mut words);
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
        let value = self
            .choices
            .value(self.region, list, text)
            .map(str::to_owned)
            .or_else(|| known(list, text));
        if value.is_none() {
            unmatched.push((list, text));
        }
        value
    }

    /// A NIK that may be stored, or why the file's may not.
    fn nik(&self, raw: &str) -> Result<Number16, ImportCode> {
        let nik = Number16::parse(raw).ok_or(ImportCode::NikDigits)?;
        if self.cards.contains(raw) {
            Err(ImportCode::NikIsCardNumber)
        } else if self.niks.get(raw).is_some_and(|times| *times > 1) {
            Err(ImportCode::NikTwice)
        } else {
            Ok(nik)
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

        let nik = raw.nik.as_deref().map(|nik| self.nik(nik)).transpose();
        // Too few digits can be put right. A number that is someone else's, or
        // may be, is better typed again.
        let nik_to_type = match nik {
            Ok(_) | Err(ImportCode::NikDigits) => raw.nik.clone(),
            Err(_) => None,
        };
        let nik = or_note(nik, &mut notes);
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
        }
    }

    /// Whether the Family is recorded: its card number is, or all its usable
    /// NIKs are, in one Family. Without any usable number its head tells.
    fn is_recorded(&self, card: Option<&Number16>, people: &[Found], rt: Option<&Rt>) -> bool {
        if card.is_some_and(|card| self.stored.cards.contains(card.as_str())) {
            return true;
        }
        let mut niks = people.iter().filter_map(|person| person.nik.as_ref());
        let Some(first) = niks.next() else {
            return card.is_none()
                && rt.is_some_and(|rt| {
                    people
                        .iter()
                        .filter(|person| person.is_head())
                        .any(|head| self.stored.namesakes(rt.place.rt_id, head).next().is_some())
                });
        };
        let family = |nik: &Number16| self.stored.niks.get(nik.as_str());
        family(first).is_some_and(|recorded| niks.all(|nik| family(nik) == Some(recorded)))
    }

    /// Whether this head may be recorded in `rt` without a NIK to tell.
    fn may_be_recorded(&self, head: &Found, rt: &Rt) -> bool {
        self.stored
            .namesakes(rt.place.rt_id, head)
            .any(|stored| !stored.has_nik || head.nik.is_none())
    }

    /// Where the rows of a Family say that it lives.
    fn home(&self, rows: &[&'a RawPerson]) -> Home<'a> {
        let mut spots = HashSet::new();
        // The first row of each place.
        let firsts: Vec<usize> = (0..rows.len())
            .filter(|&at| spots.insert(self.region.spot(&rows[at].place, self.choices)))
            .collect();
        let spot = self.region.spot(&rows[0].place, self.choices);
        let rt = (firsts.len() == 1)
            .then(|| self.region.rts.get(&spot))
            .flatten();
        let problem = match (firsts.get(1), rt) {
            (Some(&other), _) => Some((other, ImportCode::TwoPlaces)),
            (None, Some(rt)) => (!rt.active).then_some((0, ImportCode::RtInactive)),
            (None, None) if matches!(spot, Spot::Unmatched(..)) => {
                Some((0, ImportCode::HamletUnknown))
            }
            (None, None) => Some((0, ImportCode::RtUnknown)),
        };
        // The RW led to the place, so the Hamlet's name is only compared.
        let elsewhere = rt.filter(|_| self.region.has_rw).and_then(|rt| {
            rows.iter().position(|raw| {
                said(raw.place.hamlet.as_deref()).is_some()
                    && self.region.hamlet(&raw.place, self.choices) != Some(rt.place.hamlet_id)
            })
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
        people: &[Found],
        home: &Home,
    ) -> (Option<Vec<Member>>, Vec<ImportLine>, Vec<ImportLine>) {
        let first = &people[0];
        let (mut problems, mut notes) = (Vec::new(), Vec::new());
        problems.extend(home.problem.map(|(at, code)| people[at].line(code)));
        if people.len() > MEMBERS_MAX {
            problems.push(first.line(ImportCode::TooManyMembers));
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
            problems.extend(heads.err().map(|code| first.line(code)));
        }
        notes.extend(
            home.elsewhere
                .map(|at| people[at].line(ImportCode::HamletDiffers)),
        );
        for person in people {
            problems.extend(person.lines(&person.problems));
            let nik = person.nik.as_ref().map(Number16::as_str);
            if nik.is_some_and(|nik| self.stored.niks.contains_key(nik)) {
                problems.push(person.line(ImportCode::NikRecorded));
            } else if person.is_head() && home.rt.is_some_and(|rt| self.may_be_recorded(person, rt))
            {
                problems.push(person.line(ImportCode::HeadRecorded));
            }
            notes.extend(person.lines(&person.notes));
        }
        (members, problems, notes)
    }

    /// Count the words that nobody matched, each once.
    fn count_words(&self, people: &[Found], words: &mut BTreeMap<(WordList, String), UnknownWord>) {
        for person in people {
            let place = &person.raw.place;
            let hamlet = said(place.hamlet.as_deref())
                .filter(|_| !self.region.has_rw)
                .filter(|_| self.region.hamlet(place, self.choices).is_none())
                .map(|text| (WordList::Hamlet, text));
            for (list, text) in person.words.iter().copied().chain(hamlet) {
                let suggested = || match list {
                    WordList::Hamlet => self.region.hamlets.suggest(text),
                    _ => None,
                };
                words
                    .entry((list, self.region.key(list, text)))
                    .or_insert_with(|| UnknownWord {
                        list,
                        text: text.to_owned(),
                        people: 0,
                        suggested: suggested().map(|hamlet| hamlet.to_string()),
                    })
                    .people += 1;
            }
        }
    }

    fn family(
        &self,
        rows: &[&'a RawPerson],
        judged: &mut Judged,
        words: &mut BTreeMap<(WordList, String), UnknownWord>,
    ) {
        let people: Vec<Found> = rows.iter().map(|raw| self.person(raw)).collect();
        let home = self.home(rows);
        let written_card = rows[0].card_number.as_deref();
        let card_number = written_card.and_then(Number16::parse);
        if self.is_recorded(card_number.as_ref(), &people, home.rt) {
            judged.already_recorded += 1;
            return;
        }
        self.count_words(&people, words);

        let (members, mut problems, mut notes) = self.weigh(&people, &home);
        let mut left_out = Vec::new();
        if written_card.is_some() && card_number.is_none() {
            left_out.push(ImportCode::CardNumberDigits);
        }
        let address = rows.iter().find_map(|raw| said(raw.address.as_deref()));
        let address = or_note(text(address, ADDRESS_MAX), &mut left_out);
        notes.splice(0..0, people[0].lines(&left_out));

        let rt_id = home
            .rt
            .filter(|rt| rt.active)
            .map(|rt| RegionUnitId(rt.place.rt_id));
        match (rt_id, members) {
            (Some(rt_id), Some(members)) if problems.is_empty() => {
                judged.notes.append(&mut notes);
                judged.ready.push(NewFamily {
                    card: FamilyFields {
                        rt_id,
                        card_number,
                        address,
                    },
                    members,
                });
            }
            _ => {
                problems.append(&mut notes);
                let head = people.iter().find(|person| person.is_head());
                judged.refused.push(RefusedFamily {
                    row: rows[0].row,
                    head_name: head
                        .and_then(|head| head.draft.name.clone())
                        .or_else(|| said(rows[0].head_name.as_deref()).map(str::to_owned)),
                    place: home.text,
                    problems,
                    draft: FamilyDraft {
                        rt_id,
                        card_number: written_card.map(str::to_owned),
                        address,
                        members: people.into_iter().map(|person| person.draft).collect(),
                    },
                });
            }
        }
    }
}
