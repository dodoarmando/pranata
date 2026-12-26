//! Prodeskel's list of family members (Appendix B of the R2 spec): `.xls`, one
//! row per person. It names neither parents nor what a person can read. Age,
//! blood type and ethnicity are not read (D-63).

use time::{Date, format_description::well_known::Iso8601, macros::format_description};

use super::sheet::{
    FileProblem, Listing, RawPerson, RawPlace, Row, Sheet, SheetLayout, has_title, written_number,
};

/// Titles that no other layout has.
const ITS_OWN: [&str; 2] = ["Kode Keluarga", "Nama Anggota Keluarga"];

pub struct Prodeskel;

/// `dd/mm/yyyy` as `YYYY-MM-DD`. A date that cannot be read stays as it is.
fn birth_date(text: String) -> String {
    let written = format_description!("[day padding:none]/[month padding:none]/[year]");
    Date::parse(&text, &written)
        .ok()
        .and_then(|date| date.format(&Iso8601::DATE).ok())
        .unwrap_or(text)
}

impl SheetLayout for Prodeskel {
    fn recognises(titles: &[String], _sheet: &str) -> bool {
        has_title(titles, &ITS_OWN)
    }

    fn people(sheet: &Sheet) -> Result<Listing, FileProblem> {
        let name = sheet.column("Nama Anggota Keluarga")?;
        let nik = sheet.number_column("NIK", name)?;
        let card_number = sheet.number_column("Kode Keluarga", name)?;
        let rw = sheet.column("RW")?;
        let rt = sheet.column("RT")?;
        let hamlet = sheet.column("Dusun")?;
        let address = sheet.column("Alamat")?;
        let head_name = sheet.column("Nama Kepala Keluarga")?;
        let sex = sheet.column("Jenis Kelamin")?;
        let relationship = sheet.column("Hubungan")?;
        let birth_place = sheet.column("Tempat Lahir")?;
        let born = sheet.column("Tanggal Lahir")?;
        let marital_status = sheet.column("Status")?;
        let religion = sheet.column("Agama")?;
        let citizenship = sheet.column("Kewarganegaraan")?;
        let education = sheet.column("Pendidikan")?;
        let occupation = sheet.column("Pekerjaan")?;

        let read = [
            rw,
            rt,
            hamlet,
            address,
            card_number,
            head_name,
            nik,
            name,
            sex,
            relationship,
            birth_place,
            born,
            marital_status,
            religion,
            citizenship,
            education,
            occupation,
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
            head_name: Some(row.text(head_name).unwrap_or_default()),
            nik: written_number(row.text(nik)),
            name: row.text(name),
            sex: row.text(sex),
            relationship: row.text(relationship),
            birth_place: row.text(birth_place),
            birth_date: row.text(born).map(birth_date),
            marital_status: row.text(marital_status),
            religion: row.text(religion),
            citizenship: row.text(citizenship),
            education: row.text(education),
            occupation: row.text(occupation),
            unreadable: row.is_unreadable(&read),
            ..RawPerson::default()
        };
        Ok(Listing {
            people: sheet.rows.iter().map(person).collect(),
            notes: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_is_day_month_year() {
        for (text, read) in [
            ("12/03/1980", "1980-03-12"),
            ("1/9/1980", "1980-09-01"),
            ("31/02/1980", "31/02/1980"),
            ("29/02/1981", "29/02/1981"),
            ("12-03-80", "12-03-80"),
            // As a spreadsheet's own date reaches us.
            ("1980-03-12", "1980-03-12"),
        ] {
            assert_eq!(birth_date(text.to_owned()), read);
        }
    }
}
