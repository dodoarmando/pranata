//! Examples of the Monthly Recap, one or more for each row of the table of D-81.

use time::macros::date;

use super::{random::adds_up, *};

const MAWAR: Uuid = Uuid::from_u128(1);
const MELATI: Uuid = Uuid::from_u128(2);

// A couple in Mawar, a woman alone in Melati, a foreigner alone in Mawar.
const HUSBAND: ResidentId = resident(1);
const WIFE: ResidentId = resident(2);
const ALONE: ResidentId = resident(3);
const FOREIGNER: ResidentId = resident(4);
/// In the Village only where a test says so.
const OTHER: ResidentId = resident(5);
const COUPLE: FamilyId = family(1);
const SINGLE: FamilyId = family(2);
const FOREIGN: FamilyId = family(3);
const NEW: FamilyId = family(4);

const NOBODY: Four = Four {
    wna_l: 0,
    wna_p: 0,
    wni_l: 0,
    wni_p: 0,
};
const ONE_MAN: Four = Four { wni_l: 1, ..NOBODY };
const ONE_WOMAN: Four = Four { wni_p: 1, ..NOBODY };
const ONE_FOREIGNER: Four = Four { wna_l: 1, ..NOBODY };
const A_COUPLE: Four = Four {
    wni_l: 1,
    wni_p: 1,
    ..NOBODY
};

const fn resident(n: u128) -> ResidentId {
    ResidentId(Uuid::from_u128(n))
}

const fn family(n: u128) -> FamilyId {
    FamilyId(Uuid::from_u128(n))
}

fn april() -> Month {
    Month::of(date!(2027 - 04 - 01))
}

/// The Village of these tests: March 2027 is stored, April is open.
fn village() -> Facts {
    let mut facts = Facts {
        first_open: april(),
        book: BTreeMap::new(),
        changes: Vec::new(),
        people: HashMap::new(),
        family_hamlets: HashMap::from([(NEW, MELATI)]),
    };
    for (id, family, hamlet, sex, citizenship) in [
        (HUSBAND, COUPLE, MAWAR, Sex::Male, Citizenship::Wni),
        (WIFE, COUPLE, MAWAR, Sex::Female, Citizenship::Wni),
        (ALONE, SINGLE, MELATI, Sex::Female, Citizenship::Wni),
        (FOREIGNER, FOREIGN, MAWAR, Sex::Male, Citizenship::Wna),
    ] {
        let person = Counted {
            family,
            hamlet,
            sex,
            citizenship,
        };
        facts.book.insert(id, person);
        facts.family_hamlets.insert(family, hamlet);
        facts.recorded(id, sex, citizenship);
    }
    facts.recorded(OTHER, Sex::Female, Citizenship::Wni);
    facts
}

impl Facts {
    /// What is recorded about someone, never corrected.
    fn recorded(&mut self, id: ResidentId, sex: Sex, citizenship: Citizenship) {
        let person = Person {
            sex,
            citizenship,
            sex_corrected_on: None,
            citizenship_corrected_on: None,
        };
        self.people.insert(id, person);
    }

    fn correct_sex(&mut self, id: ResidentId, sex: Sex, on: Date) {
        let person = self.people.get_mut(&id).unwrap();
        person.sex = sex;
        person.sex_corrected_on = Some(on);
    }

    fn correct_citizenship(&mut self, id: ResidentId, citizenship: Citizenship, on: Date) {
        let person = self.people.get_mut(&id).unwrap();
        person.citizenship = citizenship;
        person.citizenship_corrected_on = Some(on);
    }

    fn next_seq(&self) -> i64 {
        let voids = self.changes.iter().filter_map(|change| change.void);
        let seqs = self.changes.iter().map(|change| change.seq);
        seqs.chain(voids.map(|void| void.seq)).max().unwrap_or(0) + 1
    }

    fn change(
        &mut self,
        kind: ChangeKind,
        happened_on: Date,
        people: &[(ResidentId, Option<FamilyId>, Option<FamilyId>)],
    ) -> &mut Change {
        let seq = self.next_seq();
        self.changes.push(Change {
            id: ChangeId(Uuid::new_v4()),
            seq,
            kind,
            happened_on,
            record_correction: false,
            people: people.to_vec(),
            families: Vec::new(),
            counted_in: None,
            void: None,
        });
        self.changes.last_mut().unwrap()
    }

    /// The couple moves from Mawar to Melati.
    fn couple_moves(&mut self, on: Date) -> &mut Change {
        self.family_hamlets.insert(COUPLE, MELATI);
        let change = self.change(ChangeKind::Move, on, &[]);
        change.families.push((COUPLE, MAWAR, MELATI));
        change
    }

    /// Void the newest change.
    fn void(&mut self) {
        let seq = self.next_seq();
        self.changes.last_mut().unwrap().void = Some(Void {
            seq,
            counted_in: None,
        });
    }

    /// March, the last stored month, counted the newest change.
    fn counted(&mut self) {
        self.changes.last_mut().unwrap().counted_in = Some(Month::of(date!(2027 - 03 - 01)));
    }

    /// The recap of April, which is the only month with anything in it.
    fn april(&self) -> MonthRecap {
        let mut months = recap(self, april()).unwrap();
        adds_up(&months);
        assert_eq!(months.len(), 1);
        months.remove(0)
    }
}

impl MonthRecap {
    /// What moved in a Hamlet, without the balances and the notes.
    fn moved(&self, hamlet: Uuid) -> Row {
        Row {
            opening: Balance::default(),
            closing: Balance::default(),
            notes: Vec::new(),
            ..self.rows[&hamlet].clone()
        }
    }

    /// Which changes it counted; `true` for a void.
    fn counted(&self) -> Vec<(ChangeId, bool)> {
        let changes = self.changes.iter();
        changes.map(|change| (change.id, change.void)).collect()
    }

    fn notes(&self, hamlet: Uuid) -> Vec<String> {
        let name = |id| {
            if id == MAWAR {
                "Dusun Mawar"
            } else {
                "Dusun Melati"
            }
        };
        let notes = self.rows[&hamlet].notes.iter();
        notes.map(|note| note.text(name)).collect()
    }

    fn families(&self, hamlet: Uuid) -> (i64, i64) {
        let row = &self.rows[&hamlet];
        (row.opening.families, row.closing.families)
    }
}

#[test]
fn a_month_is_written_with_four_digits_and_two() {
    let december = Month::of(date!(2026 - 12 - 15));
    assert_eq!(Month::parse("2026-12"), Some(december));
    assert_eq!(december.to_string(), "2026-12");
    assert_eq!(Month::parse("2027-01"), Some(december.next()));
    for other in [
        "",
        "2026",
        "2026-13",
        "2026-00",
        "2026-1",
        "26-12",
        "+026-12",
        "2026-12-01",
        "2026-12 ",
    ] {
        assert_eq!(Month::parse(other), None, "{other}");
    }
}

#[test]
fn a_month_knows_the_calendar() {
    for (date, first, last, next) in [
        (
            date!(2026 - 12 - 31),
            date!(2026 - 12 - 01),
            date!(2026 - 12 - 31),
            date!(2027 - 01 - 01),
        ),
        (
            date!(2027 - 02 - 28),
            date!(2027 - 02 - 01),
            date!(2027 - 02 - 28),
            date!(2027 - 03 - 01),
        ),
        (
            date!(2028 - 02 - 29),
            date!(2028 - 02 - 01),
            date!(2028 - 02 - 29),
            date!(2028 - 03 - 01),
        ),
    ] {
        let month = Month::of(date);
        assert_eq!(month, Month(first), "{date}");
        assert_eq!(month.last_day(), last, "{date}");
        assert_eq!(month.next(), Month(next), "{date}");
    }
}

#[test]
fn a_quiet_month_closes_as_it_opened() {
    let facts = village();
    let recap = facts.april();
    let mawar = Balance {
        people: Four {
            wna_l: 1,
            ..A_COUPLE
        },
        families: 2,
    };
    assert_eq!(recap.month, april());
    assert_eq!(recap.rows[&MAWAR].opening, mawar);
    assert_eq!(recap.rows[&MAWAR].closing, mawar);
    assert_eq!(recap.moved(MAWAR), Row::default());
    assert_eq!(recap.people, facts.book);
    assert_eq!(recap.changes, []);
}

#[test]
fn each_event_has_a_column_of_its_own() {
    for (kind, who, before, after, expected) in [
        (
            ChangeKind::Birth,
            OTHER,
            None,
            Some(COUPLE),
            Row {
                born: ONE_WOMAN,
                ..Row::default()
            },
        ),
        (
            ChangeKind::Arrival,
            OTHER,
            None,
            Some(COUPLE),
            Row {
                arrived: ONE_WOMAN,
                ..Row::default()
            },
        ),
        (
            ChangeKind::Death,
            HUSBAND,
            Some(COUPLE),
            None,
            Row {
                died: ONE_MAN,
                ..Row::default()
            },
        ),
        (
            ChangeKind::Departure,
            FOREIGNER,
            Some(FOREIGN),
            None,
            Row {
                left: ONE_FOREIGNER,
                ..Row::default()
            },
        ),
    ] {
        let mut facts = village();
        facts.change(kind, date!(2027 - 04 - 05), &[(who, before, after)]);
        let recap = facts.april();
        assert_eq!(recap.moved(MAWAR), expected, "{kind:?}");
        assert_eq!(recap.moved(MELATI), Row::default(), "{kind:?}");
        assert_eq!(recap.notes(MAWAR), [""; 0], "{kind:?}");
        assert_eq!(recap.counted(), [(facts.changes[0].id, false)]);
    }
}

#[test]
fn a_move_between_hamlets_is_in_both_rows() {
    let mut facts = village();
    facts.couple_moves(date!(2027 - 04 - 05));
    let recap = facts.april();
    let left = Row {
        left: A_COUPLE,
        ..Row::default()
    };
    let arrived = Row {
        arrived: A_COUPLE,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), left);
    assert_eq!(recap.moved(MELATI), arrived);
    assert_eq!(recap.notes(MAWAR), ["2 orang pindah ke Dusun Melati"]);
    assert_eq!(recap.notes(MELATI), ["2 orang pindah dari Dusun Mawar"]);
    assert_eq!(recap.families(MAWAR), (2, 1));
    assert_eq!(recap.families(MELATI), (1, 2));
    // Both went along with their Family.
    let movements = [HUSBAND, WIFE].map(|resident| {
        let before = facts.book[&resident];
        let after = Counted {
            hamlet: MELATI,
            ..before
        };
        Movement {
            resident,
            before: Some(before),
            after: Some(after),
        }
    });
    assert_eq!(recap.changes[0].movements, movements);
}

#[test]
fn a_join_between_hamlets_is_in_both_rows() {
    let mut facts = village();
    facts.change(
        ChangeKind::Regroup,
        date!(2027 - 04 - 05),
        &[
            (WIFE, Some(COUPLE), Some(SINGLE)),
            // Only their relationship changed.
            (ALONE, Some(SINGLE), Some(SINGLE)),
        ],
    );
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR).left, ONE_WOMAN);
    assert_eq!(recap.moved(MELATI).arrived, ONE_WOMAN);
    assert_eq!(recap.notes(MELATI), ["1 orang pindah dari Dusun Mawar"]);
}

#[test]
fn a_move_inside_one_hamlet_shows_nothing() {
    let mut facts = village();
    // Also when it is late.
    let change = facts.change(
        ChangeKind::Move,
        date!(2027 - 03 - 05),
        &[(HUSBAND, Some(COUPLE), Some(COUPLE))],
    );
    change.families.push((COUPLE, MAWAR, MAWAR));
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR), Row::default());
    assert_eq!(recap.notes(MAWAR), [""; 0]);
    assert_eq!(recap.changes.len(), 1);
}

#[test]
fn a_corrected_newborn_is_one_girl() {
    let mut facts = village();
    facts.change(
        ChangeKind::Birth,
        date!(2027 - 04 - 05),
        &[(OTHER, None, Some(COUPLE))],
    );
    facts.correct_sex(OTHER, Sex::Female, date!(2027 - 04 - 07));
    let recap = facts.april();
    let one_girl = Row {
        born: ONE_WOMAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), one_girl);
    assert_eq!(recap.notes(MAWAR), [""; 0]);
}

#[test]
fn a_corrected_sex_of_a_counted_person() {
    let mut facts = village();
    facts.correct_sex(HUSBAND, Sex::Female, date!(2027 - 04 - 07));
    let recap = facts.april();
    let expected = Row {
        left: ONE_MAN,
        arrived: ONE_WOMAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), expected);
    assert_eq!(recap.notes(MAWAR), ["Pembetulan jenis kelamin 1 orang"]);
    assert_eq!(recap.changes, []);
}

#[test]
fn a_corrected_citizenship_of_a_counted_person() {
    let mut facts = village();
    facts.correct_citizenship(FOREIGNER, Citizenship::Wni, date!(2027 - 05 - 07));
    // The month of the correction, although an earlier one is open.
    let months = recap(&facts, april()).unwrap();
    adds_up(&months);
    assert_eq!(months.len(), 2);
    assert_eq!(months[0].moved(MAWAR), Row::default());
    let expected = Row {
        left: ONE_FOREIGNER,
        arrived: ONE_MAN,
        ..Row::default()
    };
    assert_eq!(months[1].moved(MAWAR), expected);
    assert_eq!(
        months[1].notes(MAWAR),
        ["Pembetulan kewarganegaraan 1 orang"]
    );
}

#[test]
fn corrections_in_two_open_months_count_each_in_its_own() {
    let mut facts = village();
    facts.correct_sex(FOREIGNER, Sex::Female, date!(2027 - 04 - 07));
    facts.correct_citizenship(FOREIGNER, Citizenship::Wni, date!(2027 - 05 - 09));
    let months = recap(&facts, april()).unwrap();
    adds_up(&months);
    assert_eq!(months.len(), 2);
    let a_foreign_woman = Four { wna_p: 1, ..NOBODY };
    let in_april = Row {
        left: ONE_FOREIGNER,
        arrived: a_foreign_woman,
        ..Row::default()
    };
    let in_may = Row {
        left: a_foreign_woman,
        arrived: ONE_WOMAN,
        ..Row::default()
    };
    assert_eq!(months[0].moved(MAWAR), in_april);
    assert_eq!(months[1].moved(MAWAR), in_may);
    assert_eq!(months[0].notes(MAWAR), ["Pembetulan jenis kelamin 1 orang"]);
    assert_eq!(
        months[1].notes(MAWAR),
        ["Pembetulan kewarganegaraan 1 orang"]
    );
}

#[test]
fn a_value_that_is_put_back_moves_no_other_correction() {
    let mut facts = village();
    facts.correct_sex(HUSBAND, Sex::Female, date!(2027 - 04 - 07));
    // Corrected by mistake, and put back in May.
    facts.correct_citizenship(HUSBAND, Citizenship::Wni, date!(2027 - 05 - 09));
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR).left, ONE_MAN);
    assert_eq!(recap.moved(MAWAR).arrived, ONE_WOMAN);
    assert_eq!(recap.notes(MAWAR), ["Pembetulan jenis kelamin 1 orang"]);
}

#[test]
fn an_old_correction_counts_in_the_first_open_month() {
    let mut facts = village();
    facts.correct_sex(FOREIGNER, Sex::Female, date!(2027 - 03 - 30));
    facts.correct_citizenship(FOREIGNER, Citizenship::Wni, date!(2027 - 03 - 30));
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR).left, ONE_FOREIGNER);
    assert_eq!(recap.moved(MAWAR).arrived, ONE_WOMAN);
    assert_eq!(
        recap.notes(MAWAR),
        ["Pembetulan jenis kelamin dan kewarganegaraan 1 orang"]
    );
}

#[test]
fn corrected_and_then_left_in_one_month() {
    let mut facts = village();
    facts.correct_sex(HUSBAND, Sex::Female, date!(2027 - 04 - 07));
    facts.change(
        ChangeKind::Departure,
        date!(2027 - 04 - 09),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    let recap = facts.april();
    let expected = Row {
        left: ONE_MAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), expected);
    assert_eq!(recap.notes(MAWAR), [""; 0]);
}

#[test]
fn a_movement_tells_how_someone_was_counted() {
    let mut facts = village();
    facts.correct_sex(HUSBAND, Sex::Female, date!(2027 - 04 - 07));
    facts.correct_citizenship(HUSBAND, Citizenship::Wna, date!(2027 - 04 - 07));
    facts.change(
        ChangeKind::Death,
        date!(2027 - 04 - 20),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    let recap = facts.april();
    // As the book has them, like the column of the recap.
    let death = CountedChange {
        id: facts.changes[0].id,
        void: false,
        movements: vec![Movement {
            resident: HUSBAND,
            before: Some(Counted {
                family: COUPLE,
                hamlet: MAWAR,
                sex: Sex::Male,
                citizenship: Citizenship::Wni,
            }),
            after: None,
        }],
    };
    assert_eq!(recap.changes, [death]);
    assert_eq!(recap.moved(MAWAR).died, ONE_MAN);
}

#[test]
fn who_comes_back_enters_as_recorded_now() {
    let mut facts = village();
    facts.correct_sex(HUSBAND, Sex::Female, date!(2027 - 04 - 07));
    let on = date!(2027 - 04 - 09);
    facts.change(ChangeKind::Departure, on, &[(HUSBAND, Some(COUPLE), None)]);
    facts.change(ChangeKind::Arrival, on, &[(HUSBAND, None, Some(COUPLE))]);
    let recap = facts.april();
    let expected = Row {
        left: ONE_MAN,
        arrived: ONE_WOMAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), expected);
    assert_eq!(recap.notes(MAWAR), ["Pembetulan jenis kelamin 1 orang"]);
}

#[test]
fn a_return_to_another_hamlet_is_explained_where_it_arrives() {
    let mut facts = village();
    let on = date!(2027 - 04 - 09);
    facts.change(ChangeKind::Departure, on, &[(HUSBAND, Some(COUPLE), None)]);
    facts.change(ChangeKind::Arrival, on, &[(HUSBAND, None, Some(SINGLE))]);
    // Who enters does so as recorded now, so May has nothing left to correct.
    facts.correct_citizenship(HUSBAND, Citizenship::Wna, date!(2027 - 05 - 07));
    let months = recap(&facts, april()).unwrap();
    adds_up(&months);
    assert_eq!(months[0].moved(MELATI).arrived, ONE_FOREIGNER);
    assert_eq!(months[0].notes(MAWAR), [""; 0]);
    assert_eq!(
        months[0].notes(MELATI),
        ["Pembetulan kewarganegaraan 1 orang"]
    );
    assert_eq!(months[1].notes(MELATI), [""; 0]);
}

#[test]
fn a_voided_open_event_leaves_no_trace() {
    let quiet = village().april();
    let mut facts = village();
    facts.change(
        ChangeKind::Death,
        // A late one would have a note.
        date!(2027 - 03 - 05),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    facts.void();
    assert_eq!(facts.april(), quiet);
}

#[test]
fn a_counted_death_that_is_voided() {
    let mut facts = village();
    facts.book.remove(&HUSBAND);
    facts.change(
        ChangeKind::Death,
        date!(2027 - 03 - 05),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    facts.counted();
    facts.void();
    let recap = facts.april();
    let expected = Row {
        arrived: ONE_MAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), expected);
    assert_eq!(
        recap.notes(MAWAR),
        ["Pembatalan 1 kematian tanggal 05-03-2027"]
    );
    assert_eq!(recap.counted(), [(facts.changes[0].id, true)]);
    let back = Movement {
        resident: HUSBAND,
        before: None,
        after: Some(village().book[&HUSBAND]),
    };
    assert_eq!(recap.changes[0].movements, [back]);
}

#[test]
fn a_counted_departure_that_is_voided() {
    let mut facts = village();
    facts.book.remove(&HUSBAND);
    facts.change(
        ChangeKind::Departure,
        date!(2027 - 03 - 05),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    facts.counted();
    facts.void();
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR).arrived, ONE_MAN);
    assert_eq!(
        recap.notes(MAWAR),
        ["Pembatalan 1 kepindahan tanggal 05-03-2027"]
    );
}

#[test]
fn a_counted_birth_or_arrival_that_is_voided() {
    for (kind, note) in [
        (
            ChangeKind::Birth,
            "Pembatalan 1 kelahiran tanggal 05-03-2027",
        ),
        (
            ChangeKind::Arrival,
            "Pembatalan 1 kedatangan tanggal 05-03-2027",
        ),
    ] {
        let mut facts = village();
        facts.change(
            kind,
            date!(2027 - 03 - 05),
            &[(HUSBAND, None, Some(COUPLE))],
        );
        facts.counted();
        facts.void();
        let recap = facts.april();
        let expected = Row {
            left: ONE_MAN,
            ..Row::default()
        };
        assert_eq!(recap.moved(MAWAR), expected, "{kind:?}");
        assert_eq!(recap.notes(MAWAR), [note]);
    }
}

/// The void of a return puts back what was recorded before it, which may be
/// another sex than the one a stored month counted, and never corrected.
#[test]
fn a_counted_return_under_another_sex_that_is_voided() {
    let mut facts = village();
    facts.change(
        ChangeKind::Arrival,
        date!(2027 - 03 - 05),
        &[(HUSBAND, None, Some(COUPLE))],
    );
    facts.counted();
    facts.void();
    facts.recorded(HUSBAND, Sex::Female, Citizenship::Wni);
    let recap = facts.april();
    let expected = Row {
        left: ONE_MAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), expected);
    assert_eq!(
        recap.notes(MAWAR),
        ["Pembatalan 1 kedatangan tanggal 05-03-2027"]
    );
}

/// March was stored while a return that it did not count said another sex. The
/// void of that return took it back, and nobody ever corrected it.
#[test]
fn a_difference_without_a_date_counts_in_the_first_open_month() {
    let mut facts = village();
    facts.recorded(HUSBAND, Sex::Female, Citizenship::Wni);
    let recap = facts.april();
    let expected = Row {
        left: ONE_MAN,
        arrived: ONE_WOMAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), expected);
}

#[test]
fn a_counted_move_that_is_voided() {
    let mut facts = village();
    for id in [HUSBAND, WIFE] {
        facts.book.get_mut(&id).unwrap().hamlet = MELATI;
    }
    facts.couple_moves(date!(2027 - 03 - 05));
    facts.counted();
    facts.void();
    facts.family_hamlets.insert(COUPLE, MAWAR);
    let recap = facts.april();
    assert_eq!(recap.moved(MELATI).left, A_COUPLE);
    assert_eq!(recap.moved(MAWAR).arrived, A_COUPLE);
    assert_eq!(
        recap.notes(MELATI),
        ["Pembatalan 2 orang pindah dari Dusun Mawar tanggal 05-03-2027"]
    );
    assert_eq!(
        recap.notes(MAWAR),
        ["Pembatalan 2 orang pindah ke Dusun Melati tanggal 05-03-2027"]
    );
}

#[test]
fn what_a_stored_month_counted_is_not_counted_again() {
    let mut facts = village();
    facts.book.remove(&HUSBAND);
    facts.change(
        ChangeKind::Death,
        date!(2027 - 03 - 05),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    facts.counted();
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR), Row::default());
    assert_eq!(recap.changes, []);
}

#[test]
fn a_late_death_after_a_move() {
    let mut facts = village();
    facts.couple_moves(date!(2027 - 04 - 10));
    facts.change(
        ChangeKind::Death,
        date!(2027 - 03 - 14),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    let recap = facts.april();
    let mawar = Row {
        left: A_COUPLE,
        ..Row::default()
    };
    let melati = Row {
        arrived: A_COUPLE,
        died: ONE_MAN,
        ..Row::default()
    };
    assert_eq!(recap.moved(MAWAR), mawar);
    assert_eq!(recap.moved(MELATI), melati);
    assert_eq!(
        recap.notes(MELATI),
        [
            "1 kematian tanggal 14-03-2027 baru dicatat",
            "2 orang pindah dari Dusun Mawar"
        ]
    );
}

#[test]
fn a_late_birth_before_a_move_in_the_same_month() {
    let born_on = date!(2027 - 04 - 03);
    let birth = [(OTHER, None, Some(COUPLE))];

    let mut typed_after = village();
    typed_after.couple_moves(date!(2027 - 04 - 10));
    typed_after.change(ChangeKind::Birth, born_on, &birth);
    let recap = typed_after.april();
    assert_eq!(recap.moved(MAWAR).born, NOBODY);
    assert_eq!(recap.moved(MELATI).born, ONE_WOMAN);
    assert_eq!(recap.moved(MELATI).arrived, A_COUPLE);

    let mut typed_before = village();
    typed_before.change(ChangeKind::Birth, born_on, &birth);
    typed_before.couple_moves(date!(2027 - 04 - 10));
    let recap = typed_before.april();
    assert_eq!(recap.moved(MAWAR).born, ONE_WOMAN);
    assert_eq!(recap.moved(MELATI).born, NOBODY);
    assert_eq!(
        recap.moved(MELATI).arrived,
        Four {
            wni_p: 2,
            ..A_COUPLE
        }
    );
}

#[test]
fn a_family_is_where_it_was_in_an_earlier_open_month() {
    let mut facts = village();
    facts.couple_moves(date!(2027 - 05 - 10));
    facts.change(
        ChangeKind::Birth,
        date!(2027 - 04 - 03),
        &[(OTHER, None, Some(COUPLE))],
    );
    let months = recap(&facts, april()).unwrap();
    adds_up(&months);
    assert_eq!(months.len(), 2);
    assert_eq!(months[0].moved(MAWAR).born, ONE_WOMAN);
    assert_eq!(months[1].notes(MELATI), ["3 orang pindah dari Dusun Mawar"]);
}

#[test]
fn an_emptied_family_is_used_again_elsewhere() {
    let mut facts = village();
    facts.book.remove(&ALONE);
    let change = facts.change(
        ChangeKind::Arrival,
        date!(2027 - 04 - 05),
        &[(OTHER, None, Some(SINGLE))],
    );
    change.families.push((SINGLE, MELATI, MAWAR));
    facts.family_hamlets.insert(SINGLE, MAWAR);
    let recap = facts.april();
    assert_eq!(recap.moved(MAWAR).arrived, ONE_WOMAN);
    // Nobody lived there and nothing happened there.
    assert!(!recap.rows.contains_key(&MELATI));
}

#[test]
fn who_turns_out_not_to_have_left_goes_along_with_their_family() {
    let mut facts = village();
    let on = date!(2027 - 04 - 05);
    facts.change(ChangeKind::Departure, on, &[(ALONE, Some(SINGLE), None)]);
    facts.void();
    // Recorded while nobody was left in that Family.
    let change = facts.change(ChangeKind::Arrival, on, &[(OTHER, None, Some(SINGLE))]);
    change.families.push((SINGLE, MELATI, MAWAR));
    facts.family_hamlets.insert(SINGLE, MAWAR);
    let recap = facts.april();
    assert_eq!(recap.moved(MELATI).left, ONE_WOMAN);
    assert_eq!(recap.notes(MAWAR), ["1 orang pindah dari Dusun Melati"]);
}

#[test]
fn families_come_and_go() {
    let mut facts = village();
    let on = date!(2027 - 04 - 05);
    facts.change(ChangeKind::Regroup, on, &[(WIFE, Some(COUPLE), Some(NEW))]);
    facts.change(ChangeKind::Death, on, &[(FOREIGNER, Some(FOREIGN), None)]);
    let recap = facts.april();
    assert_eq!(recap.families(MAWAR), (2, 1));
    assert_eq!(recap.families(MELATI), (1, 2));
}

#[test]
fn december_opens_january() {
    let mut facts = village();
    facts.first_open = Month::of(date!(2027 - 12 - 01));
    for (on, who, from) in [
        (date!(2027 - 12 - 31), HUSBAND, COUPLE),
        (date!(2028 - 01 - 01), WIFE, COUPLE),
        (date!(2028 - 02 - 28), ALONE, SINGLE),
        (date!(2028 - 02 - 29), FOREIGNER, FOREIGN),
    ] {
        facts.change(ChangeKind::Departure, on, &[(who, Some(from), None)]);
    }
    let months = recap(&facts, Month::of(date!(2028 - 03 - 15))).unwrap();
    adds_up(&months);
    let counted = months.iter().map(|m| (m.month.last_day(), m.changes.len()));
    assert_eq!(
        counted.collect::<Vec<_>>(),
        [
            (date!(2027 - 12 - 31), 1),
            (date!(2028 - 01 - 31), 1),
            (date!(2028 - 02 - 29), 2),
            (date!(2028 - 03 - 31), 0),
        ]
    );
    assert_eq!(months[0].moved(MAWAR).left, ONE_MAN);
    assert_eq!(months[1].moved(MAWAR).left, ONE_WOMAN);
    assert!(months[3].rows.is_empty());
}

#[test]
fn a_first_month_that_has_not_begun_shows_once_it_counts_something() {
    let mut facts = village();
    let march = Month::of(date!(2027 - 03 - 20));
    assert_eq!(recap(&facts, march).unwrap(), []);
    facts.change(
        ChangeKind::Departure,
        date!(2027 - 03 - 20),
        &[(HUSBAND, Some(COUPLE), None)],
    );
    let months = recap(&facts, march).unwrap();
    assert_eq!(months.len(), 1);
    assert_eq!(months[0].month, april());
}

#[test]
fn a_note_adds_up_the_same_kind_and_date() {
    let mut facts = village();
    for (on, who, from) in [
        (date!(2027 - 03 - 14), HUSBAND, COUPLE),
        (date!(2027 - 03 - 14), WIFE, COUPLE),
        (date!(2027 - 03 - 15), FOREIGNER, FOREIGN),
    ] {
        facts.change(ChangeKind::Departure, on, &[(who, Some(from), None)]);
    }
    facts.changes[2].record_correction = true;
    assert_eq!(
        facts.april().notes(MAWAR),
        [
            "2 kepindahan tanggal 14-03-2027 baru dicatat",
            "1 kepindahan tanggal 15-03-2027 baru dicatat",
            "1 orang koreksi pencatatan"
        ]
    );
}

#[test]
fn facts_that_contradict_each_other_are_refused() {
    let on = date!(2027 - 04 - 05);
    let refused = |facts: &Facts| recap(facts, april()).unwrap_err();

    let mut elsewhere = village();
    let id = elsewhere
        .change(ChangeKind::Death, on, &[(HUSBAND, Some(SINGLE), None)])
        .id;
    assert_eq!(refused(&elsewhere), Inconsistent::Resident(id, HUSBAND));

    let mut twice = village();
    twice.couple_moves(on);
    let id = twice.couple_moves(on).id;
    assert_eq!(refused(&twice), Inconsistent::Family(id, COUPLE));

    let mut nowhere = village();
    nowhere.family_hamlets.remove(&NEW);
    let id = nowhere
        .change(ChangeKind::Regroup, on, &[(WIFE, Some(COUPLE), Some(NEW))])
        .id;
    assert_eq!(refused(&nowhere), Inconsistent::Family(id, NEW));

    let mut unknown = village();
    unknown.people.remove(&WIFE);
    assert_eq!(refused(&unknown), Inconsistent::Unknown(WIFE));
}
