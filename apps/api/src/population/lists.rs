//! The family card's own lists (D-74): shipped with Pranata, not editable,
//! stored as codes and printed in words.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// One list of the card. Each row is the variant, the word stored and sent,
/// Dukcapil's number and the words on the card. `$value` is a `tt`: `utoipa`
/// cannot read a `literal` that a macro hands on, and the contract would then
/// name the variants instead of the words.
macro_rules! card_list {
    (
        $(#[$meta:meta])*
        $name:ident: $number:ty {
            $($variant:ident = $value:tt, $n:expr, $label:literal;)+
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
        pub enum $name {
            $(#[serde(rename = $value)] $variant,)+
        }

        impl $name {
            /// In Dukcapil's order.
            pub const ALL: [Self; [$($value),+].len()] = [$(Self::$variant),+];

            /// The word stored in the database and sent over the API.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $value,)+
                }
            }

            /// The words on the family card.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$variant => $label,)+
                }
            }

            /// Dukcapil's number.
            #[must_use]
            pub const fn number(self) -> $number {
                match self {
                    $(Self::$variant => $n,)+
                }
            }

            /// Read a stored word. `None` for one this release does not know,
            /// which a newer release may have written (D-50).
            #[must_use]
            pub fn from_word(word: &str) -> Option<Self> {
                Self::ALL.into_iter().find(|value| value.as_str() == word)
            }

            fn choices() -> Vec<Choice> {
                Self::ALL
                    .into_iter()
                    .map(|v| Choice { value: v.as_str(), label: v.label() })
                    .collect()
            }
        }
    };
}

card_list! {
    Sex: u8 {
        Male = "male", 1, "Laki-laki";
        Female = "female", 2, "Perempuan";
    }
}

card_list! {
    /// Relationship to the head of the Family.
    Relationship: u8 {
        Head = "head", 1, "Kepala Keluarga";
        Husband = "husband", 2, "Suami";
        Wife = "wife", 3, "Istri";
        Child = "child", 4, "Anak";
        ChildInLaw = "child_in_law", 5, "Menantu";
        Grandchild = "grandchild", 6, "Cucu";
        Parent = "parent", 7, "Orang Tua";
        ParentInLaw = "parent_in_law", 8, "Mertua";
        Relative = "relative", 9, "Famili Lain";
        Helper = "helper", 10, "Pembantu";
        Other = "other", 11, "Lainnya";
    }
}

card_list! {
    /// `Ended` is Pranata's own (D-74): Prodeskel does not say whether a
    /// marriage ended by divorce or by death, so it has no number.
    MaritalStatus: Option<u8> {
        Single = "single", Some(1), "Belum Kawin";
        Married = "married", Some(2), "Kawin";
        Divorced = "divorced", Some(3), "Cerai Hidup";
        Widowed = "widowed", Some(4), "Cerai Mati";
        Ended = "ended", None, "Janda/Duda";
    }
}

card_list! {
    Religion: u8 {
        Islam = "islam", 1, "Islam";
        Protestant = "protestant", 2, "Kristen";
        Catholic = "catholic", 3, "Katolik";
        Hindu = "hindu", 4, "Hindu";
        Buddhist = "buddhist", 5, "Buddha";
        Confucian = "confucian", 6, "Khonghucu";
        Belief = "belief", 7, "Kepercayaan terhadap Tuhan YME";
    }
}

card_list! {
    /// The last level finished.
    Education: u8 {
        None = "none", 1, "Tidak/Belum Sekolah";
        PrimaryUnfinished = "primary_unfinished", 2, "Belum Tamat SD/Sederajat";
        Primary = "primary", 3, "Tamat SD/Sederajat";
        Junior = "junior", 4, "SLTP/Sederajat";
        Senior = "senior", 5, "SLTA/Sederajat";
        Diploma2 = "diploma_2", 6, "Diploma I/II";
        Diploma3 = "diploma_3", 7, "Akademi/Diploma III/Sarjana Muda";
        Bachelor = "bachelor", 8, "Diploma IV/Strata I";
        Master = "master", 9, "Strata II";
        Doctor = "doctor", 10, "Strata III";
    }
}

card_list! {
    Citizenship: u8 {
        Wni = "wni", 1, "WNI";
        Wna = "wna", 2, "WNA";
    }
}

card_list! {
    /// Scripts a person can read, for column 10 of B.1.
    Reads: u8 {
        L = "l", 1, "Latin";
        D = "d", 2, "Daerah";
        A = "a", 3, "Arab";
        Al = "al", 4, "Arab dan Latin";
        Ad = "ad", 5, "Arab dan Daerah";
        Ald = "ald", 6, "Arab, Latin, dan Daerah";
    }
}

/// Labels of Dukcapil's occupations; the one with code `n` is at `n - 1`.
static OCCUPATIONS: LazyLock<Vec<String>> = LazyLock::new(|| {
    csv::Reader::from_reader(include_str!("../../data/occupations.csv").as_bytes())
        .deserialize::<(usize, String)>()
        .enumerate()
        .map(|(index, row)| {
            let (code, label) = row.expect("the bundled occupations are well formed");
            assert_eq!(code, index + 1, "an occupation's code is its place");
            label
        })
        .collect()
});

/// An occupation of form F-1.01, by its number (see `data/SOURCE.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(into = "i16", try_from = "i16")]
#[schema(value_type = i16, minimum = 1, maximum = 99)]
pub struct Occupation(i16);

impl Occupation {
    /// `None` when the list has no such number.
    #[must_use]
    pub fn new(code: i16) -> Option<Self> {
        let index = usize::try_from(code).ok()?.checked_sub(1)?;
        (index < OCCUPATIONS.len()).then_some(Self(code))
    }

    /// Every occupation, by number.
    pub fn all() -> impl Iterator<Item = Self> {
        (1..).map_while(Self::new)
    }

    #[must_use]
    pub const fn code(self) -> i16 {
        self.0
    }

    /// The words on the form.
    #[must_use]
    pub fn label(self) -> &'static str {
        &OCCUPATIONS[usize::from(self.0.unsigned_abs()) - 1]
    }
}

impl From<Occupation> for i16 {
    fn from(occupation: Occupation) -> Self {
        occupation.0
    }
}

impl TryFrom<i16> for Occupation {
    type Error = &'static str;

    fn try_from(code: i16) -> Result<Self, Self::Error> {
        Self::new(code).ok_or("unknown occupation")
    }
}

/// A value of a list and the words to show for it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Choice {
    pub value: &'static str,
    pub label: &'static str,
}

/// An occupation, whose value is its number.
#[derive(Debug, Serialize, ToSchema)]
pub struct OccupationChoice {
    pub value: Occupation,
    pub label: &'static str,
}

/// Every list of the family card. The web keeps no words of its own, so the
/// screen and the print say the same.
#[derive(Debug, Serialize, ToSchema)]
pub struct PopulationLists {
    pub sex: Vec<Choice>,
    pub relationship: Vec<Choice>,
    pub marital_status: Vec<Choice>,
    pub religion: Vec<Choice>,
    pub education: Vec<Choice>,
    pub occupation: Vec<OccupationChoice>,
    pub citizenship: Vec<Choice>,
    pub reads: Vec<Choice>,
}

impl PopulationLists {
    #[must_use]
    pub fn all() -> Self {
        Self {
            sex: Sex::choices(),
            relationship: Relationship::choices(),
            marital_status: MaritalStatus::choices(),
            religion: Religion::choices(),
            education: Education::choices(),
            occupation: Occupation::all()
                .map(|value| OccupationChoice {
                    value,
                    label: value.label(),
                })
                .collect(),
            citizenship: Citizenship::choices(),
            reads: Reads::choices(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Value, Dukcapil's number and the words on the card, in order.
    macro_rules! rows {
        ($list:ident) => {
            $list::ALL
                .iter()
                .map(|v| (v.as_str(), v.number(), v.label()))
                .collect::<Vec<_>>()
        };
    }

    #[test]
    fn every_list_is_in_dukcapils_order() {
        assert_eq!(
            rows!(Sex),
            [("male", 1, "Laki-laki"), ("female", 2, "Perempuan")]
        );
        assert_eq!(
            rows!(Relationship),
            [
                ("head", 1, "Kepala Keluarga"),
                ("husband", 2, "Suami"),
                ("wife", 3, "Istri"),
                ("child", 4, "Anak"),
                ("child_in_law", 5, "Menantu"),
                ("grandchild", 6, "Cucu"),
                ("parent", 7, "Orang Tua"),
                ("parent_in_law", 8, "Mertua"),
                ("relative", 9, "Famili Lain"),
                ("helper", 10, "Pembantu"),
                ("other", 11, "Lainnya"),
            ]
        );
        assert_eq!(
            rows!(MaritalStatus),
            [
                ("single", Some(1), "Belum Kawin"),
                ("married", Some(2), "Kawin"),
                ("divorced", Some(3), "Cerai Hidup"),
                ("widowed", Some(4), "Cerai Mati"),
                ("ended", None, "Janda/Duda"),
            ]
        );
        assert_eq!(
            rows!(Religion),
            [
                ("islam", 1, "Islam"),
                ("protestant", 2, "Kristen"),
                ("catholic", 3, "Katolik"),
                ("hindu", 4, "Hindu"),
                ("buddhist", 5, "Buddha"),
                ("confucian", 6, "Khonghucu"),
                ("belief", 7, "Kepercayaan terhadap Tuhan YME"),
            ]
        );
        assert_eq!(
            rows!(Education),
            [
                ("none", 1, "Tidak/Belum Sekolah"),
                ("primary_unfinished", 2, "Belum Tamat SD/Sederajat"),
                ("primary", 3, "Tamat SD/Sederajat"),
                ("junior", 4, "SLTP/Sederajat"),
                ("senior", 5, "SLTA/Sederajat"),
                ("diploma_2", 6, "Diploma I/II"),
                ("diploma_3", 7, "Akademi/Diploma III/Sarjana Muda"),
                ("bachelor", 8, "Diploma IV/Strata I"),
                ("master", 9, "Strata II"),
                ("doctor", 10, "Strata III"),
            ]
        );
        assert_eq!(rows!(Citizenship), [("wni", 1, "WNI"), ("wna", 2, "WNA")]);
        assert_eq!(
            rows!(Reads),
            [
                ("l", 1, "Latin"),
                ("d", 2, "Daerah"),
                ("a", 3, "Arab"),
                ("al", 4, "Arab dan Latin"),
                ("ad", 5, "Arab dan Daerah"),
                ("ald", 6, "Arab, Latin, dan Daerah"),
            ]
        );
    }

    /// The API sends and reads the same word that the database stores.
    #[test]
    fn a_value_travels_as_it_is_stored() {
        macro_rules! check {
            ($($list:ident),*) => {$(
                for value in $list::ALL {
                    let json = serde_json::to_value(value).unwrap();
                    assert_eq!(json, value.as_str());
                    assert_eq!(serde_json::from_value::<$list>(json).unwrap(), value);
                }
            )*};
        }
        check!(
            Sex,
            Relationship,
            MaritalStatus,
            Religion,
            Education,
            Citizenship,
            Reads
        );
    }

    #[test]
    fn the_occupations_are_the_forms_99() {
        let occupations = Occupation::all().collect::<Vec<_>>();
        let codes: Vec<i16> = occupations.iter().map(|o| o.code()).collect();
        assert_eq!(codes, (1..=99).collect::<Vec<i16>>());
        for (code, label) in [
            (1, "Belum/Tidak Bekerja"),
            (2, "Mengurus Rumah Tangga"),
            (3, "Pelajar/Mahasiswa"),
            (9, "Petani/Pekebun"),
            (88, "Wiraswasta"),
            (96, "Pekerja Pengolahan, Kerajinan"),
            (99, "Lainnya"),
        ] {
            assert_eq!(Occupation::new(code).unwrap().label(), label);
        }
    }

    #[test]
    fn the_contract_names_the_words_that_travel() {
        macro_rules! words {
            ($($list:ident),+) => {
                $(
                    let schema = serde_json::to_value(<$list as utoipa::PartialSchema>::schema());
                    let words: Vec<_> = $list::ALL.iter().map(|v| v.as_str()).collect();
                    assert_eq!(schema.unwrap()["enum"], serde_json::json!(words));
                )+
            };
        }
        words!(
            Sex,
            Relationship,
            MaritalStatus,
            Religion,
            Education,
            Citizenship,
            Reads
        );
    }

    #[test]
    fn an_occupation_outside_the_list_is_refused() {
        for code in [-1, 0, 100] {
            assert_eq!(Occupation::new(code), None);
            assert!(serde_json::from_value::<Occupation>(code.into()).is_err());
        }
        let farmer: Occupation = serde_json::from_value(9.into()).unwrap();
        assert_eq!(serde_json::to_value(farmer).unwrap(), 9);
    }
}
