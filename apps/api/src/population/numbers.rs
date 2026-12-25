//! NIK and family card numbers (D-68, D-72): how they are read, hidden and
//! compared with what was typed.

use time::{Date, Month};

use super::lists::Sex;

/// How many leading digits stay visible: they name a region (D-68).
const VISIBLE: usize = 6;
/// What a woman's day of birth is raised by in her NIK.
const FEMALE_DAY: u8 = 40;

/// 16 ASCII digits, a NIK or a family card number. Debug prints it masked,
/// so a log line cannot hold one by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Number16(String);

impl Number16 {
    /// `None` unless `text` is exactly 16 ASCII digits.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        (text.len() == 16 && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| Self(text.to_owned()))
    }

    /// The full number: for storing it, and for a reveal or a print.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The region digits, with the rest hidden.
    #[must_use]
    pub fn masked(&self) -> String {
        format!("{}{}", &self.0[..VISIBLE], "•".repeat(16 - VISIBLE))
    }

    /// The day, month and two-digit year a NIK holds, and the sex its day
    /// says.
    fn birth_digits(&self) -> (u8, u8, u8, Sex) {
        let pair = |at: usize| {
            let digits = &self.0.as_bytes()[at..at + 2];
            (digits[0] - b'0') * 10 + (digits[1] - b'0')
        };
        let (day, sex) = match pair(6) {
            day if day > FEMALE_DAY => (day - FEMALE_DAY, Sex::Female),
            day => (day, Sex::Male),
        };
        (day, pair(8), pair(10), sex)
    }
}

impl std::fmt::Debug for Number16 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.masked())
    }
}

/// What a NIK says about its holder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NikFacts {
    pub birth_date: Date,
    pub sex: Sex,
}

/// The birth date and sex in a NIK, or `None` when its digits are no date.
/// The year has two digits: it is read as this century unless that date lies
/// after `today`. A suggestion only, since someone past 100 reads as young.
#[must_use]
pub fn read_nik(nik: &Number16, today: Date) -> Option<NikFacts> {
    let (day, month, year, sex) = nik.birth_digits();
    let month = Month::try_from(month).ok()?;
    let in_century =
        |century: i32| Date::from_calendar_date(century + i32::from(year), month, day).ok();
    // 2000 has every date that 1900 has, so a failure here is final.
    let recent = in_century(2000)?;
    let birth_date = if recent <= today {
        recent
    } else {
        in_century(1900)?
    };
    Some(NikFacts { birth_date, sex })
}

/// Which of the typed facts a NIK contradicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mismatch {
    pub birth_date: bool,
    pub sex: bool,
}

/// Compares day, month, the year's last two digits and the sex. A warning,
/// never a refusal (D-72): some NIKs were issued with mistakes.
#[must_use]
pub fn mismatch(nik: &Number16, birth_date: Option<Date>, sex: Sex) -> Mismatch {
    let (day, month, year, nik_sex) = nik.birth_digits();
    Mismatch {
        birth_date: birth_date.is_some_and(|typed| {
            (typed.day(), u8::from(typed.month())) != (day, month)
                || typed.year().rem_euclid(100) != i32::from(year)
        }),
        sex: sex != nik_sex,
    }
}

#[cfg(test)]
mod tests {
    use time::{Date, Month};

    use super::*;

    fn date(year: i32, month: u8, day: u8) -> Date {
        Date::from_calendar_date(year, Month::try_from(month).unwrap(), day).unwrap()
    }

    fn read(nik: &str) -> Option<(Date, Sex)> {
        let nik = Number16::parse(nik).unwrap();
        read_nik(&nik, date(2026, 11, 25)).map(|facts| (facts.birth_date, facts.sex))
    }

    #[test]
    fn a_nik_says_the_birth_date_and_the_sex() {
        assert_eq!(
            read("9999991203800001"),
            Some((date(1980, 3, 12), Sex::Male))
        );
        assert_eq!(
            read("9999995507830002"),
            Some((date(1983, 7, 15), Sex::Female))
        );
    }

    #[test]
    fn the_century_is_this_one_up_to_today() {
        assert_eq!(
            read("9999992511260001"),
            Some((date(2026, 11, 25), Sex::Male))
        );
        assert_eq!(
            read("9999992611260001"),
            Some((date(1926, 11, 26), Sex::Male))
        );
    }

    #[test]
    fn a_nik_without_a_real_date_says_nothing() {
        assert_eq!(read("9999993102800001"), None);
        assert_eq!(read("9999990013800001"), None);
    }

    /// 1900 had no 29 February, 2000 had one.
    #[test]
    fn a_leap_day_of_year_00_is_read_as_2000() {
        assert_eq!(
            read("9999992902000001"),
            Some((date(2000, 2, 29), Sex::Male))
        );
    }

    #[test]
    fn only_sixteen_digits_are_a_number() {
        for text in [
            "999999120380001",
            "99999912038000011",
            "99999912O3800001",
            " 999999120380001",
            "９999991203800001",
        ] {
            assert!(Number16::parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn a_number_shows_only_its_region() {
        let nik = Number16::parse("9999991203800001").unwrap();
        assert_eq!(nik.as_str(), "9999991203800001");
        assert_eq!(nik.masked(), "999999••••••••••");
        assert_eq!(format!("{nik:?}"), "999999••••••••••");
    }

    #[test]
    fn a_nik_is_compared_with_what_was_typed() {
        let nik = Number16::parse("9999991203800001").unwrap();
        let cases = [
            (Some(date(1980, 3, 12)), Sex::Male, false, false),
            // A NIK cannot tell the century.
            (Some(date(1880, 3, 12)), Sex::Male, false, false),
            (None, Sex::Male, false, false),
            (Some(date(1980, 3, 13)), Sex::Male, true, false),
            (Some(date(1980, 4, 12)), Sex::Male, true, false),
            (Some(date(1981, 3, 12)), Sex::Male, true, false),
            (Some(date(1980, 3, 12)), Sex::Female, false, true),
        ];
        for (birth_date, sex, date_differs, sex_differs) in cases {
            assert_eq!(
                mismatch(&nik, birth_date, sex),
                Mismatch {
                    birth_date: date_differs,
                    sex: sex_differs
                },
                "{birth_date:?} {sex:?}"
            );
        }
    }

    #[test]
    fn a_womans_day_is_compared_without_the_40() {
        let nik = Number16::parse("9999995507830002").unwrap();
        assert_eq!(
            mismatch(&nik, Some(date(1983, 7, 15)), Sex::Female),
            Mismatch {
                birth_date: false,
                sex: false
            }
        );
    }
}
