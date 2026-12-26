//! The words of a file and what they mean on the family card (D-74, D-79).
//! What nobody matched is asked, never guessed.

use std::collections::HashMap;

use crate::population::lists::{
    Citizenship, Education, MaritalStatus, Occupation, Relationship, Religion, Sex,
};

use super::WordList;

/// How far a Hamlet's name may be from another to be suggested for it.
const SUGGESTED_WITHIN: usize = 2;
/// What stands in front of a Hamlet's name, beside the Village's own term.
const HAMLET_TERMS: [&str; 3] = ["dusun", "dsn", "dn"];

/// A text without what tells two spellings of a word apart: only its letters
/// and digits, in lower case.
pub(super) fn normalise(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Words that are no label of the family card, normalised. Only those of the
/// spec's Appendix B were seen in a file; the others are what Prodeskel is
/// expected to hold.
const RELATIONSHIPS: &[(Relationship, &[&str])] = &[
    (
        Relationship::Child,
        &["anakkandung", "anaktiri", "anakangkat"],
    ),
    (Relationship::Parent, &["ayah", "ibu"]),
    (
        Relationship::Relative,
        &[
            "saudara",
            "kakak",
            "adik",
            "keponakan",
            "paman",
            "tante",
            "sepupu",
            "kakek",
            "nenek",
        ],
    ),
];
/// `OpenSID` also says whether a marriage or a divorce was registered.
const MARITAL_STATUSES: &[(MaritalStatus, &[&str])] = &[
    (MaritalStatus::Ended, &["jandaduda", "janda", "duda"]),
    (
        MaritalStatus::Married,
        &["kawintercatat", "kawinbelumtercatat"],
    ),
    (
        MaritalStatus::Divorced,
        &["ceraihiduptercatat", "ceraihidupbelumtercatat"],
    ),
];
const CITIZENSHIPS: &[(Citizenship, &[&str])] = &[
    (Citizenship::Wni, &["warganegaraindonesia"]),
    (Citizenship::Wna, &["warganegaraasing"]),
];
const RELIGIONS: &[(Religion, &[&str])] = &[
    (Religion::Catholic, &["katholik"]),
    (Religion::Buddhist, &["budha"]),
    (Religion::Confucian, &["konghucu", "konghuchu"]),
    (
        Religion::Belief,
        &[
            "kepercayaankepadatuhanyme",
            "kepercayaanterhadaptuhanymelainnya",
        ],
    ),
];
const UNSCHOOLED: &[&str] = &[
    "tidakpernahsekolah",
    "belumsekolah",
    "belummasuktkkelompokbermain",
    "sedangtkkelompokbermain",
];
const OCCUPATIONS: &[(i16, &[&str])] = &[
    (1, &["belumbekerja", "tidakbekerja"]),
    (2, &["iburumahtangga"]),
    (3, &["pelajar"]),
    (4, &["purnawirawan"]),
    (5, &["pegawainegerisipil"]),
    (6, &["tni"]),
    (7, &["polri"]),
    (9, &["petani"]),
    (15, &["karyawanperusahaanswasta"]),
    (20, &["buruhtani"]),
    // The form misprints it: "Buruh Pertenakan".
    (22, &["buruhpeternakan"]),
    // OpenSID's words for these.
    (32, &["penatarias"]),
    (55, &["dutabesar"]),
    (63, &["anggotadprdkabupatenkota"]),
    (65, &["guruswasta"]),
    (73, &["bidanswasta"]),
    (74, &["perawatswasta"]),
];

/// Prodeskel's levels of school: the level, what *Tamat* means, and what
/// *Sedang* and *Tidak tamat* mean, which is the level finished before.
const SCHOOLS: &[(&str, Education, Education)] = &[
    ("sd", Education::Primary, Education::PrimaryUnfinished),
    ("sltp", Education::Junior, Education::Primary),
    ("slta", Education::Senior, Education::Junior),
    ("d1", Education::Diploma2, Education::Senior),
    ("d2", Education::Diploma2, Education::Senior),
    ("d3", Education::Diploma3, Education::Senior),
    ("d4", Education::Bachelor, Education::Senior),
    ("s1", Education::Bachelor, Education::Senior),
    ("s2", Education::Master, Education::Bachelor),
    ("s3", Education::Doctor, Education::Master),
];

/// The value of the pair that lists `word`.
fn listed<T: Copy>(table: &[(T, &[&str])], word: &str) -> Option<T> {
    table
        .iter()
        .find(|(_, words)| words.contains(&word))
        .map(|(value, _)| *value)
}

fn education(word: &str) -> Option<Education> {
    if UNSCHOOLED.contains(&word) {
        return Some(Education::None);
    }
    // OpenSID's short form of the card's "Sarjana Muda".
    if word == "akademidiplomaiiismuda" {
        return Some(Education::Diploma3);
    }
    let level = |rest: &str| {
        let school = rest.strip_suffix("sederajat").unwrap_or(rest);
        SCHOOLS.iter().find(|(name, ..)| *name == school)
    };
    if let Some(rest) = word.strip_prefix("tamat") {
        level(rest).map(|(_, finished, _)| *finished)
    } else {
        word.strip_prefix("sedang")
            .or_else(|| word.strip_prefix("tidaktamat"))
            .and_then(level)
            .map(|(_, _, before)| *before)
    }
}

/// The value that `text` has in `list`, as the API writes it: a label of the
/// family card or a word that is known to mean one. A Hamlet is no word of
/// ours: see [`HamletNames`].
pub(super) fn known(list: WordList, text: &str) -> Option<String> {
    let word = normalise(text);
    macro_rules! find {
        ($list:ident, $others:expr) => {
            $list::ALL
                .into_iter()
                .find(|value| normalise(value.label()) == word)
                .or_else(|| $others)
                .map(|value| value.as_str().to_owned())
        };
    }
    match list {
        WordList::Hamlet => None,
        WordList::Relationship => find!(Relationship, listed(RELATIONSHIPS, &word)),
        WordList::MaritalStatus => find!(MaritalStatus, listed(MARITAL_STATUSES, &word)),
        WordList::Citizenship => find!(Citizenship, listed(CITIZENSHIPS, &word)),
        WordList::Religion => find!(Religion, listed(RELIGIONS, &word)),
        WordList::Education => find!(Education, education(&word)),
        WordList::Occupation => Occupation::all()
            .find(|occupation| normalise(occupation.label()) == word)
            .map(Occupation::code)
            .or_else(|| listed(OCCUPATIONS, &word))
            .map(|code| code.to_string()),
    }
}

/// Whether `value` is one of `list`, as [`known`] writes it. A Hamlet's is
/// for [`HamletNames`] to know.
pub(super) fn is_value(list: WordList, value: &str) -> bool {
    match list {
        WordList::Hamlet => false,
        WordList::Relationship => Relationship::from_word(value).is_some(),
        WordList::MaritalStatus => MaritalStatus::from_word(value).is_some(),
        WordList::Citizenship => Citizenship::from_word(value).is_some(),
        WordList::Religion => Religion::from_word(value).is_some(),
        WordList::Education => Education::from_word(value).is_some(),
        WordList::Occupation => value
            .parse()
            .is_ok_and(|code| Occupation::new(code).is_some()),
    }
}

/// Sex is no list a User can be asked about: a person without one is typed.
pub(super) fn sex(text: &str) -> Option<Sex> {
    let word = normalise(text);
    match word.as_str() {
        "l" | "lk" => Some(Sex::Male),
        "p" | "pr" => Some(Sex::Female),
        _ => Sex::ALL
            .into_iter()
            .find(|value| normalise(value.label()) == word),
    }
}

/// The Village's Hamlets, by a name without the term in front of it.
pub(super) struct HamletNames<T> {
    terms: Vec<String>,
    /// `None` for a name that two Hamlets share but for the term, such as
    /// "Mawar" and "Dusun Mawar": nobody can tell which one a file means.
    hamlets: HashMap<String, Option<T>>,
}

impl<T: Copy> HamletNames<T> {
    /// `term` is the Village's own word for a Hamlet.
    pub(super) fn new(term: &str, hamlets: impl IntoIterator<Item = (String, T)>) -> Self {
        let mut names = Self {
            terms: HAMLET_TERMS
                .into_iter()
                .map(str::to_owned)
                .chain([normalise(term)])
                .collect(),
            hamlets: HashMap::new(),
        };
        for (name, hamlet) in hamlets {
            let name = names.bare(&name);
            names
                .hamlets
                .entry(name)
                .and_modify(|shared| *shared = None)
                .or_insert(Some(hamlet));
        }
        names
    }

    /// The name normalised, without a term in front: "Dsn. Mawar" is "mawar".
    /// A term alone is a name.
    pub(super) fn bare(&self, name: &str) -> String {
        let words: Vec<String> = name
            .split(|character: char| !character.is_alphanumeric())
            .map(normalise)
            .filter(|word| !word.is_empty())
            .collect();
        (1..words.len())
            .find(|&length| self.terms.contains(&words[..length].concat()))
            .map_or_else(|| words.concat(), |length| words[length..].concat())
    }

    /// What two spellings of one Hamlet have in common. A name that two of them
    /// share keeps its term, so that each spelling can be asked about.
    pub(super) fn key(&self, name: &str) -> String {
        let bare = self.bare(name);
        match self.hamlets.get(&bare) {
            Some(None) => normalise(name),
            _ => bare,
        }
    }

    pub(super) fn find(&self, name: &str) -> Option<T> {
        self.hamlets.get(&self.bare(name)).copied().flatten()
    }

    /// The only Hamlet whose name is nearly this one.
    pub(super) fn suggest(&self, name: &str) -> Option<T> {
        let name = self.bare(name);
        let mut near = self
            .hamlets
            .iter()
            .filter(|(hamlet, _)| strsim::levenshtein(hamlet, &name) <= SUGGESTED_WITHIN)
            .map(|(_, hamlet)| *hamlet);
        near.next().flatten().filter(|_| near.next().is_none())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn assert_known(list: WordList, words: &[(&str, &str)]) {
        for (text, value) in words {
            assert_eq!(known(list, text).as_deref(), Some(*value), "{text}");
            assert!(is_value(list, value), "{value}");
        }
    }

    #[test]
    fn spelling_does_not_count() {
        assert_eq!(normalise(" Laki-Laki "), "lakilaki");
        assert_eq!(normalise("Tamat SLTA/sederajat"), "tamatsltasederajat");
        assert_eq!(normalise("D-1 / Élan"), "d1élan");
        assert_eq!(normalise(" - "), "");
    }

    #[test]
    fn every_label_of_the_card_is_known() {
        macro_rules! labels {
            ($($list:ident),+) => {$(
                for value in $list::ALL {
                    let spelled = value.label().to_uppercase().replace(' ', "  ");
                    assert_known(WordList::$list, &[(&spelled, value.as_str())]);
                }
            )+};
        }
        labels!(
            Relationship,
            MaritalStatus,
            Citizenship,
            Religion,
            Education
        );
        let mut seen = HashSet::new();
        for occupation in Occupation::all() {
            let code = occupation.code().to_string();
            assert_known(WordList::Occupation, &[(occupation.label(), &code)]);
            assert!(seen.insert(normalise(occupation.label())), "{code}");
        }
    }

    #[test]
    fn relationships_of_prodeskel() {
        assert_known(
            WordList::Relationship,
            &[
                ("Anak Kandung", "child"),
                ("Anak Tiri", "child"),
                ("anak angkat", "child"),
                ("Ayah", "parent"),
                ("Ibu", "parent"),
                ("Orang Tua", "parent"),
                ("Famili lain", "relative"),
                ("Saudara", "relative"),
                ("Kakak", "relative"),
                ("Adik", "relative"),
                ("Keponakan", "relative"),
                ("Paman", "relative"),
                ("Tante", "relative"),
                ("Sepupu", "relative"),
                ("Kakek", "relative"),
                ("Nenek", "relative"),
            ],
        );
        assert_eq!(known(WordList::Relationship, "Sepupu Jauh"), None);
    }

    #[test]
    fn marital_statuses_citizenships_and_religions_of_prodeskel() {
        assert_known(
            WordList::MaritalStatus,
            &[
                ("Janda/Duda", "ended"),
                ("Janda", "ended"),
                ("Duda", "ended"),
            ],
        );
        assert_known(
            WordList::Citizenship,
            &[
                ("Warga Negara Indonesia", "wni"),
                ("Warga Negara Asing", "wna"),
            ],
        );
        assert_known(
            WordList::Religion,
            &[
                ("Katholik", "catholic"),
                ("Budha", "buddhist"),
                ("Konghucu", "confucian"),
                ("Konghuchu", "confucian"),
                ("Kong Hu Cu", "confucian"),
                ("Kepercayaan Kepada Tuhan YME", "belief"),
            ],
        );
    }

    #[test]
    fn education_is_the_last_level_finished() {
        assert_known(
            WordList::Education,
            &[
                ("Tamat SD/sederajat", "primary"),
                ("Tamat SLTP/sederajat", "junior"),
                ("Tamat SLTA/sederajat", "senior"),
                ("Tamat D-1/sederajat", "diploma_2"),
                ("Tamat D-2/sederajat", "diploma_2"),
                ("Tamat D-3/sederajat", "diploma_3"),
                ("Tamat D-4/sederajat", "bachelor"),
                ("Tamat S-1/sederajat", "bachelor"),
                ("Tamat S-2", "master"),
                ("Tamat S-3/sederajat", "doctor"),
                ("Sedang SD/sederajat", "primary_unfinished"),
                ("Tidak tamat SD/sederajat", "primary_unfinished"),
                ("Sedang SLTP/sederajat", "primary"),
                ("Tidak tamat SLTP/sederajat", "primary"),
                ("Sedang SLTA/sederajat", "junior"),
                ("Sedang D-1/sederajat", "senior"),
                ("Sedang D-2/sederajat", "senior"),
                ("Sedang D-3/sederajat", "senior"),
                ("Sedang D-4/sederajat", "senior"),
                ("Sedang S-1/sederajat", "senior"),
                ("Sedang S-2/sederajat", "bachelor"),
                ("Sedang S-3/sederajat", "master"),
                ("Tidak pernah sekolah", "none"),
                ("Belum sekolah", "none"),
                ("Belum masuk TK/Kelompok Bermain", "none"),
                ("Sedang TK/Kelompok Bermain", "none"),
            ],
        );
        for unknown in ["Tamat", "Sedang", "SD", "Tamat SLB", "sederajat"] {
            assert_eq!(known(WordList::Education, unknown), None, "{unknown}");
        }
    }

    #[test]
    fn occupations_of_prodeskel() {
        assert_known(
            WordList::Occupation,
            &[
                ("Petani", "9"),
                ("Buruh Tani", "20"),
                ("Buruh Peternakan", "22"),
                ("Buruh Pertenakan", "22"),
                ("Pegawai Negeri Sipil", "5"),
                ("TNI", "6"),
                ("POLRI", "7"),
                ("Pelajar", "3"),
                ("Ibu Rumah Tangga", "2"),
                ("Belum Bekerja", "1"),
                ("Tidak Bekerja", "1"),
                ("Karyawan Perusahaan Swasta", "15"),
                ("Pensiunan", "4"),
                ("Purnawirawan", "4"),
                ("Guru swasta", "65"),
                ("Bidan swasta", "73"),
                ("Perawat swasta", "74"),
            ],
        );
        for (code, label) in [(65, "Guru"), (73, "Bidan"), (74, "Perawat")] {
            assert_eq!(Occupation::new(code).unwrap().label(), label);
        }
        assert_eq!(known(WordList::Occupation, "Pawang Hujan"), None);
        assert!(!is_value(WordList::Occupation, "100"));
    }

    #[test]
    fn sex_is_a_word_or_its_letter() {
        assert_eq!(sex("Laki-Laki"), Some(Sex::Male));
        assert_eq!(sex("PEREMPUAN"), Some(Sex::Female));
        assert_eq!(sex("L"), Some(Sex::Male));
        assert_eq!(sex("P"), Some(Sex::Female));
        assert_eq!(sex("LK"), Some(Sex::Male));
        assert_eq!(sex("Pr."), Some(Sex::Female));
        assert_eq!(sex("-"), None);
    }

    fn hamlets(term: &str, names: &[&'static str]) -> HamletNames<&'static str> {
        HamletNames::new(term, names.iter().map(|name| ((*name).to_owned(), *name)))
    }

    #[test]
    fn a_hamlet_is_compared_without_its_term() {
        let names = hamlets("Kampung Adat", &["Mawar", "Dusun Tua"]);
        for text in [
            "MAWAR",
            "Dusun Mawar",
            "Dsn. Mawar",
            "dn mawar",
            "KAMPUNG ADAT MAWAR",
        ] {
            assert_eq!(names.find(text), Some("Mawar"), "{text}");
        }
        assert_eq!(names.find("Tua"), Some("Dusun Tua"));
        for text in ["", "Dusun", "Mawar Baru", "Dusunan"] {
            assert_eq!(names.find(text), None, "{text}");
        }
    }

    #[test]
    fn two_hamlets_with_one_name_are_asked_about() {
        let names = hamlets("Dusun", &["Mawar", "Dusun Mawar", "Melati"]);
        for text in ["Mawar", "Dusun Mawar", "Dsn. Mawar"] {
            assert_eq!(names.find(text), None, "{text}");
            assert_eq!(names.suggest(text), None, "{text}");
        }
        // They are two questions, since they may have two answers.
        assert_ne!(names.key("MAWAR"), names.key("Dusun Mawar"));
        assert_eq!(names.key("MELATI"), names.key("Dusun Melati"));
        assert_eq!(names.find("Dusun Melati"), Some("Melati"));
    }

    #[test]
    fn only_one_near_hamlet_is_suggested() {
        let names = hamlets("Dusun", &["Mawar", "Melati", "I", "II"]);
        assert_eq!(names.suggest("Dsn Mawwarr"), Some("Mawar"));
        assert_eq!(names.suggest("Mawarindah"), None);
        // Both are within two edits.
        assert_eq!(names.suggest("III"), None);
    }
}
