//! `OpenSID`'s resident sheet (Appendix B of the R2 spec): `.xlsx`, the keys in
//! the first row in any order, one row per person. A coded column holds `OpenSID`'s
//! number or its label. Blood type, ethnicity and the other columns that
//! Pranata has no place for are not read (D-63).

use super::{
    ImportCode, ImportLine,
    sheet::{
        FileProblem, Listing, RawPerson, RawPlace, Row, Sheet, SheetLayout, day_first_date,
        has_title, is_living, written_number,
    },
};
use crate::population::lists::{
    Citizenship, Education, MaritalStatus, Occupation, Relationship, Religion, Sex,
};

/// Keys that no other layout has.
const ITS_OWN: [&str; 2] = ["kk_level", "status_dasar"];
/// What stands in column B of the row below the last person.
const END: &str = "###";
/// `OpenSID`'s list of occupations ends here, with *Lainnya*. On the family card
/// this number is another occupation.
const OTHER_OCCUPATION: u8 = 89;

pub struct OpenSid;

/// The words for a coded cell. A label stays as it is, and so does a number
/// that no list has, to be asked about. `OpenSID` writes 0 for nothing.
fn coded(text: Option<String>, label: impl Fn(u8) -> Option<&'static str>) -> Option<String> {
    let text = text.filter(|text| text != "0")?;
    Some(
        text.parse()
            .ok()
            .and_then(label)
            .map_or(text, str::to_owned),
    )
}

/// The words of a list whose Dukcapil numbers `OpenSID` uses.
macro_rules! labels {
    ($list:ident, $number:expr) => {
        |code| {
            $list::ALL
                .into_iter()
                .find(|value| value.number() == $number(code))
                .map($list::label)
        }
    };
}

/// `OpenSID`'s third citizenship is none of the card's, so it is asked about.
fn citizenship(code: u8) -> Option<&'static str> {
    if code == 3 {
        return Some("Dua Kewarganegaraan");
    }
    labels!(Citizenship, std::convert::identity)(code)
}

fn occupation(code: u8) -> Option<&'static str> {
    if code == OTHER_OCCUPATION {
        return Some("Lainnya");
    }
    // Those beyond are the card's alone, so nobody can tell what one means.
    if code > OTHER_OCCUPATION {
        return None;
    }
    Occupation::new(code.into()).map(Occupation::label)
}

impl SheetLayout for OpenSid {
    fn recognises(titles: &[String], _sheet: &str) -> bool {
        has_title(titles, &ITS_OWN)
    }

    fn ends_at(row: &Row) -> bool {
        row.text(1).is_some_and(|text| text == END)
    }

    fn people(sheet: &Sheet) -> Result<Listing, FileProblem> {
        let name = sheet.column("nama")?;
        let nik = sheet.number_column("nik", name)?;
        let card_number = sheet.number_column("no_kk", name)?;
        let address = sheet.column("alamat")?;
        let hamlet = sheet.column("dusun")?;
        let rw = sheet.column("rw")?;
        let rt = sheet.column("rt")?;
        let sex = sheet.column("sex")?;
        let birth_place = sheet.column("tempatlahir")?;
        let born = sheet.column("tanggallahir")?;
        let religion = sheet.column("agama_id")?;
        let education = sheet.column("pendidikan_kk_id")?;
        let occupied = sheet.column("pekerjaan_id")?;
        let marital_status = sheet.column("status_kawin")?;
        let relationship = sheet.column("kk_level")?;
        let citizen = sheet.column("warganegara_id")?;
        let father_name = sheet.column("nama_ayah")?;
        let mother_name = sheet.column("nama_ibu")?;
        let status = sheet.column("status_dasar")?;
        let notes = sheet.column("ket")?;

        let read = [
            name,
            nik,
            card_number,
            address,
            hamlet,
            rw,
            rt,
            sex,
            birth_place,
            born,
            religion,
            education,
            occupied,
            marital_status,
            relationship,
            citizen,
            father_name,
            mother_name,
            status,
            notes,
        ];

        let person = |row: &Row| RawPerson {
            row: row.number,
            place: RawPlace {
                hamlet: row.text(hamlet),
                rw: row.text(rw),
                rt: row.text(rt),
            },
            address: row.text(address),
            card_number: written_number(row.text(card_number)),
            head_name: None,
            nik: written_number(row.text(nik)),
            name: row.text(name),
            sex: coded(row.text(sex), labels!(Sex, std::convert::identity)),
            relationship: coded(
                row.text(relationship),
                labels!(Relationship, std::convert::identity),
            ),
            birth_place: row.text(birth_place),
            birth_date: row.text(born).map(day_first_date),
            marital_status: coded(row.text(marital_status), labels!(MaritalStatus, Some)),
            religion: coded(
                row.text(religion),
                labels!(Religion, std::convert::identity),
            ),
            citizenship: coded(row.text(citizen), citizenship),
            education: coded(
                row.text(education),
                labels!(Education, std::convert::identity),
            ),
            occupation: coded(row.text(occupied), occupation),
            father_name: row.text(father_name),
            mother_name: row.text(mother_name),
            notes: row.text(notes),
            unreadable: row.is_unreadable(&read),
        };

        let mut listing = Listing::default();
        for row in &sheet.rows {
            // A row of nobody without a status is judged, so that it is told.
            let living = row
                .text(status)
                .map_or_else(|| row.text(name).is_none(), |status| is_living(&status));
            if living {
                listing.people.push(person(row));
            } else {
                listing.notes.push(ImportLine {
                    row: row.number,
                    name: row.text(name),
                    code: ImportCode::NotLivingHere,
                });
            }
        }
        Ok(listing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::population::import::{WordList, words};

    fn means(list: WordList, text: &str, value: &str) {
        assert_eq!(words::known(list, text).as_deref(), Some(value), "{text}");
    }

    /// Every number of the card's lists is translated to words that mean the
    /// same value.
    #[test]
    fn every_number_of_every_list_is_read() {
        macro_rules! check {
            ($($list:ident => $word_list:ident),+) => {$(
                for value in $list::ALL {
                    let number = value.number().to_string();
                    let label = coded(Some(number), labels!($list, std::convert::identity));
                    means(WordList::$word_list, &label.unwrap(), value.as_str());
                }
            )+};
        }
        check!(
            Relationship => Relationship,
            Religion => Religion,
            Education => Education,
            Citizenship => Citizenship
        );
        for value in MaritalStatus::ALL {
            let Some(number) = value.number() else {
                continue;
            };
            let label = coded(Some(number.to_string()), labels!(MaritalStatus, Some));
            means(WordList::MaritalStatus, &label.unwrap(), value.as_str());
        }
        for value in Sex::ALL {
            let number = value.number().to_string();
            let label = coded(Some(number), labels!(Sex, std::convert::identity));
            assert_eq!(words::sex(&label.unwrap()), Some(value));
        }
        for code in 1..OTHER_OCCUPATION {
            let label = coded(Some(code.to_string()), occupation).unwrap();
            means(WordList::Occupation, &label, &code.to_string());
        }
    }

    /// The labels of `app/Enums` of `OpenSID`, list by list, in the order of
    /// their numbers. Of its occupations only those that the card words
    /// differently stand here.
    #[test]
    fn opensids_labels_are_read() {
        for (list, labels) in [
            (
                WordList::Relationship,
                &[
                    ("KEPALA KELUARGA", "head"),
                    ("SUAMI", "husband"),
                    ("ISTRI", "wife"),
                    ("ANAK", "child"),
                    ("MENANTU", "child_in_law"),
                    ("CUCU", "grandchild"),
                    ("ORANGTUA", "parent"),
                    ("MERTUA", "parent_in_law"),
                    ("FAMILI LAIN", "relative"),
                    ("PEMBANTU", "helper"),
                    ("LAINNYA", "other"),
                ][..],
            ),
            (
                WordList::Religion,
                &[
                    ("ISLAM", "islam"),
                    ("KRISTEN", "protestant"),
                    ("KATHOLIK", "catholic"),
                    ("HINDU", "hindu"),
                    ("BUDHA", "buddhist"),
                    ("KHONGHUCU", "confucian"),
                    ("Kepercayaan Terhadap Tuhan YME / Lainnya", "belief"),
                ],
            ),
            (
                WordList::Education,
                &[
                    ("TIDAK/BELUM SEKOLAH", "none"),
                    ("BELUM TAMAT SD/SEDERAJAT", "primary_unfinished"),
                    ("TAMAT SD/SEDERAJAT", "primary"),
                    ("SLTP/SEDERAJAT", "junior"),
                    ("SLTA/SEDERAJAT", "senior"),
                    ("DIPLOMA I/II", "diploma_2"),
                    ("AKADEMI/DIPLOMA III/S. MUDA", "diploma_3"),
                    ("DIPLOMA IV/STRATA I", "bachelor"),
                    ("STRATA II", "master"),
                    ("STRATA III", "doctor"),
                ],
            ),
            (
                WordList::MaritalStatus,
                &[
                    ("BELUM KAWIN", "single"),
                    ("KAWIN", "married"),
                    ("KAWIN TERCATAT", "married"),
                    ("KAWIN BELUM TERCATAT", "married"),
                    ("CERAI HIDUP", "divorced"),
                    ("CERAI HIDUP TERCATAT", "divorced"),
                    ("CERAI HIDUP BELUM TERCATAT", "divorced"),
                    ("CERAI MATI", "widowed"),
                ],
            ),
            (WordList::Citizenship, &[("WNI", "wni"), ("WNA", "wna")]),
            (
                WordList::Occupation,
                &[
                    ("BURUH PETERNAKAN", "22"),
                    ("PENATA RIAS", "32"),
                    ("DUTA BESAR", "55"),
                    ("ANGGOTA DPRD KABUPATEN/KOTA", "63"),
                    ("LAINNYA", "99"),
                ],
            ),
        ] {
            for (label, value) in labels {
                means(list, label, value);
            }
        }
    }

    #[test]
    fn opensids_occupations_end_with_its_other() {
        assert_eq!(occupation(89), Some("Lainnya"));
        for beyond in [90, 99, 100] {
            assert_eq!(occupation(beyond), None, "{beyond}");
        }
    }
}
