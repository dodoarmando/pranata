//! The list of residents that the regency's civil registry exports from SIAK
//! (Appendix B of the R2 spec): `.xls`, one row per person, labels instead of
//! codes. It names no Hamlet and no citizenship. Its columns about officers and
//! dates of change are civil servants' personal data, and are not read, nor are
//! blood type and disability (D-63).

use super::{
    ImportCode, ImportLine,
    sheet::{
        FileProblem, Listing, RawPerson, RawPlace, Row, Sheet, SheetLayout, day_first_date,
        has_title, is_living, written_number,
    },
};
use crate::population::lists::Citizenship;

/// Titles that no other layout has.
const ITS_OWN: [&str; 2] = ["Nama Penduduk", "SHDK"];

pub struct Siak;

impl SheetLayout for Siak {
    fn recognises(titles: &[String], _sheet: &str) -> bool {
        has_title(titles, &ITS_OWN)
    }

    fn people(sheet: &Sheet) -> Result<Listing, FileProblem> {
        let name = sheet.column("Nama Penduduk")?;
        let nik = sheet.number_column("NIK", name)?;
        let card_number = sheet.number_column("Nomor KK", name)?;
        let status = sheet.column("Status")?;
        let birth_place = sheet.column("Tempat Lahir")?;
        let born = sheet.column("Tanggal Lahir")?;
        let sex = sheet.column("Kelamin")?;
        let father_name = sheet.column("Ayah")?;
        let mother_name = sheet.column("Ibu")?;
        let marital_status = sheet.column("Status Kawin")?;
        let relationship = sheet.column("SHDK")?;
        let religion = sheet.column("Agama")?;
        let address = sheet.column("Alamat")?;
        let rw = sheet.column("RW")?;
        let rt = sheet.column("RT")?;
        let education = sheet.column("Pendidikan")?;
        let occupation = sheet.column("Pekerjaan")?;

        let read = [
            name,
            nik,
            card_number,
            status,
            birth_place,
            born,
            sex,
            father_name,
            mother_name,
            marital_status,
            relationship,
            religion,
            address,
            rw,
            rt,
            education,
            occupation,
        ];

        let person = |row: &Row| RawPerson {
            row: row.number,
            place: RawPlace {
                hamlet: None,
                rw: row.text(rw),
                rt: row.text(rt),
            },
            address: row.text(address),
            card_number: written_number(row.text(card_number)),
            head_name: None,
            nik: written_number(row.text(nik)),
            name: row.text(name),
            sex: row.text(sex),
            relationship: row.text(relationship),
            birth_place: row.text(birth_place),
            birth_date: row.text(born).map(day_first_date),
            marital_status: row.text(marital_status),
            religion: row.text(religion),
            citizenship: Some(Citizenship::Wni.label().to_owned()),
            education: row.text(education),
            occupation: row.text(occupation),
            father_name: row.text(father_name),
            mother_name: row.text(mother_name),
            notes: None,
            unreadable: row.is_unreadable(&read),
        };

        let mut listing = Listing::default();
        listing.notes.push(ImportLine {
            row: 0,
            name: None,
            code: ImportCode::CitizenshipAssumed,
        });
        for row in &sheet.rows {
            // The spec gives no rule for an empty status, and a list of
            // residents is taken at its word.
            if row.text(status).is_none_or(|status| is_living(&status)) {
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
