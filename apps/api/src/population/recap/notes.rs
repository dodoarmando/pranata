//! The notes column of the Monthly Recap in words (D-81): everything beyond an
//! ordinary event of the month. It counts people and never names one.

use time::Date;
use uuid::Uuid;

use super::ChangeKind;

/// One line of the notes of a Hamlet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Note {
    pub people: i64,
    pub what: What,
}

/// What a note is about. The order is that of the notes in a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum What {
    /// An event of an earlier month.
    Late {
        event: Event,
        on: Date,
    },
    /// The people changed Hamlet: from or to the one named. `late` is the date
    /// when that was in an earlier month.
    Moved {
        direction: Direction,
        hamlet: Uuid,
        late: Option<Date>,
    },
    Corrected(Correction),
    /// The void of an event that an earlier month counted.
    Voided {
        event: Event,
        on: Date,
    },
    /// As `Voided`, of a change of Hamlet.
    MoveVoided {
        direction: Direction,
        hamlet: Uuid,
        on: Date,
    },
    /// The event only puts the records right.
    RecordCorrection,
}

/// What an event did to one person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Event {
    Birth,
    Death,
    Arrival,
    Departure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    From,
    To,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Correction {
    Sex,
    Citizenship,
    Both,
}

impl Note {
    /// The note in Indonesian. `hamlet` gives a Hamlet as the Village calls
    /// it, such as "Dusun Mawar".
    pub fn text<'a>(&self, hamlet: impl Fn(Uuid) -> &'a str) -> String {
        let people = self.people;
        let moved = |direction: Direction, id| {
            let direction = match direction {
                Direction::From => "dari",
                Direction::To => "ke",
            };
            format!("{people} orang pindah {direction} {}", hamlet(id))
        };
        match self.what {
            What::Late { event, on } => {
                let event = event.word();
                format!("{people} {event} tanggal {} baru dicatat", written(on))
            }
            What::Moved {
                direction,
                hamlet,
                late: None,
            } => moved(direction, hamlet),
            What::Moved {
                direction,
                hamlet,
                late: Some(on),
            } => format!(
                "{} tanggal {} baru dicatat",
                moved(direction, hamlet),
                written(on)
            ),
            What::Corrected(correction) => {
                let what = match correction {
                    Correction::Sex => "jenis kelamin",
                    Correction::Citizenship => "kewarganegaraan",
                    Correction::Both => "jenis kelamin dan kewarganegaraan",
                };
                format!("Pembetulan {what} {people} orang")
            }
            What::Voided { event, on } => {
                let event = event.word();
                format!("Pembatalan {people} {event} tanggal {}", written(on))
            }
            What::MoveVoided {
                direction,
                hamlet,
                on,
            } => format!(
                "Pembatalan {} tanggal {}",
                moved(direction, hamlet),
                written(on)
            ),
            What::RecordCorrection => format!("{people} orang koreksi pencatatan"),
        }
    }
}

impl Event {
    /// What a change of `kind` did to someone whom it brought into the Village,
    /// or took out of it.
    #[must_use]
    pub const fn of(kind: ChangeKind, enters: bool) -> Self {
        match (enters, kind) {
            (true, ChangeKind::Birth) => Self::Birth,
            (true, _) => Self::Arrival,
            (false, ChangeKind::Death) => Self::Death,
            (false, _) => Self::Departure,
        }
    }

    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Birth => "kelahiran",
            Self::Death => "kematian",
            Self::Arrival => "kedatangan",
            Self::Departure => "kepindahan",
        }
    }
}

/// `DD-MM-YYYY`.
pub(in crate::population) fn written(date: Date) -> String {
    let (year, month, day) = date.to_calendar_date();
    format!("{day:02}-{:02}-{year:04}", u8::from(month))
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    const MAWAR: Uuid = Uuid::from_u128(1);

    fn text(people: i64, what: What) -> String {
        Note { people, what }.text(|id| {
            assert_eq!(id, MAWAR);
            "Dusun Mawar"
        })
    }

    #[test]
    fn a_late_event_tells_its_date() {
        let on = date!(2027 - 03 - 14);
        for (event, expected) in [
            (Event::Birth, "1 kelahiran tanggal 14-03-2027 baru dicatat"),
            (Event::Death, "1 kematian tanggal 14-03-2027 baru dicatat"),
            (
                Event::Arrival,
                "1 kedatangan tanggal 14-03-2027 baru dicatat",
            ),
            (
                Event::Departure,
                "1 kepindahan tanggal 14-03-2027 baru dicatat",
            ),
        ] {
            assert_eq!(text(1, What::Late { event, on }), expected);
        }
    }

    #[test]
    fn a_move_names_the_other_hamlet() {
        for (direction, expected) in [
            (Direction::From, "3 orang pindah dari Dusun Mawar"),
            (Direction::To, "3 orang pindah ke Dusun Mawar"),
        ] {
            let moved = What::Moved {
                direction,
                hamlet: MAWAR,
                late: None,
            };
            assert_eq!(text(3, moved), expected);
        }
    }

    #[test]
    fn a_late_move_tells_its_date() {
        let moved = What::Moved {
            direction: Direction::From,
            hamlet: MAWAR,
            late: Some(date!(2027 - 03 - 14)),
        };
        assert_eq!(
            text(3, moved),
            "3 orang pindah dari Dusun Mawar tanggal 14-03-2027 baru dicatat"
        );
    }

    #[test]
    fn a_correction_says_what_was_corrected() {
        for (correction, expected) in [
            (Correction::Sex, "Pembetulan jenis kelamin 1 orang"),
            (
                Correction::Citizenship,
                "Pembetulan kewarganegaraan 1 orang",
            ),
            (
                Correction::Both,
                "Pembetulan jenis kelamin dan kewarganegaraan 1 orang",
            ),
        ] {
            assert_eq!(text(1, What::Corrected(correction)), expected);
        }
    }

    #[test]
    fn a_void_tells_what_it_undoes() {
        let on = date!(2027 - 03 - 02);
        assert_eq!(
            text(
                1,
                What::Voided {
                    event: Event::Birth,
                    on
                }
            ),
            "Pembatalan 1 kelahiran tanggal 02-03-2027"
        );
        let moved = What::MoveVoided {
            direction: Direction::To,
            hamlet: MAWAR,
            on,
        };
        assert_eq!(
            text(3, moved),
            "Pembatalan 3 orang pindah ke Dusun Mawar tanggal 02-03-2027"
        );
    }

    #[test]
    fn a_record_correction_is_told() {
        assert_eq!(
            text(1, What::RecordCorrection),
            "1 orang koreksi pencatatan"
        );
    }
}
