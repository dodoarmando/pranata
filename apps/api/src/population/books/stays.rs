//! The Temporary Stay Register, B.4 (D-62): everyone who arrived in one year, in
//! that order, with every identity number in full. It is never stored.

use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Date;
use utoipa::ToSchema;

use super::{Signed, SignedPaper, columns::B4, one_line, parts, signers::signatures};
use crate::{
    ApiError,
    audit::FieldChange,
    ids::UserId,
    population::{
        access::Mode,
        families::snapshot,
        lists::{Citizenship, Sex},
        prints::{Pdf, PrintRecord, record, sex_letter},
        recap::notes::written,
        stays::{Stay, arrived_between, days_of},
    },
    print::{self, Layout, Print, Printer},
};

/// How a Temporary Stay Register is asked for.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StayRegisterInput {
    /// The year they arrived in, from 1900 to this one.
    pub year: i32,
    /// The paper and who signs.
    #[serde(default)]
    pub signed: SignedPaper,
}

/// Print the Temporary Stay Register of a year as the stays are recorded now.
/// Whether `actor` may see the numbers is the caller's to check.
///
/// # Errors
/// 422 `validation_failed` (`year`, `invalid`) or `signer_inactive`; 503
/// `print_busy`.
pub async fn print_register(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    actor: UserId,
    today: Date,
    input: &StayRegisterInput,
) -> Result<Pdf, ApiError> {
    let year = input.year;
    let days = days_of(year, today)?;
    let mut tx = snapshot(db).await?;
    let (ids, stays) = arrived_between(&mut tx, days).await?;
    drop(tx);

    let title = "Buku Penduduk Sementara".to_owned();
    let subtitle = Some(format!("Tahun {year}"));
    let head = print::head(db, title, subtitle, mode == Mode::Demo, today).await?;
    let signed = Signed::new(&head, signatures(db, &input.signed).await?);
    let rows: Vec<_> = (1..).zip(&stays).map(cells).collect();
    let bytes = printer
        .render(Print {
            layout: Layout::Stays,
            paper: input.signed.paper,
            head,
            parts: parts(&B4, &rows, None, &signed),
        })
        .await?;

    record(
        db,
        actor,
        PrintRecord {
            kind: "stay_register",
            filter: vec![
                FieldChange::plain("year", Value::Null, year.into()),
                // Who was on it, as B.1 lists its Residents (D-88).
                FieldChange::plain("stay_ids", Value::Null, json!(ids)),
            ],
            full_numbers: true,
            // None of them is a Resident.
            residents: &[],
        },
    )
    .await?;
    Ok(Pdf {
        bytes,
        file_name: format!("buku-penduduk-sementara-{year}.pdf"),
    })
}

/// A cell for each column of [`B4`]. What is not known stays empty, but someone
/// without an occupation has a dash, as the form asks.
fn cells((number, stay): (usize, &Stay)) -> Vec<String> {
    let text = |text: &Option<String>| text.as_deref().map_or_default(one_line);
    let letter = |sex| {
        let letter = if stay.sex == sex { sex_letter(sex) } else { "" };
        letter.to_owned()
    };
    // One of two columns, as for the sex.
    let (nationality, origin) = match stay.nationality {
        Citizenship::Wni => (Citizenship::Wni.label().to_owned(), String::new()),
        Citizenship::Wna => (String::new(), text(&stay.country_of_origin)),
    };
    let born = stay.birth_date.map(written);
    let cells = vec![
        number.to_string(),
        one_line(&stay.name),
        letter(Sex::Male),
        letter(Sex::Female),
        stay.identity_number
            .as_ref()
            .map_or_default(|number| number.as_str().to_owned()),
        listed([
            text(&stay.birth_place),
            // The number stays on the line of its word.
            born.or_else(|| stay.age.map(|age| format!("{age}\u{a0}tahun")))
                .unwrap_or_default(),
        ]),
        stay.occupation
            .as_deref()
            .map_or_else(|| "-".to_owned(), one_line),
        nationality,
        origin,
        text(&stay.from),
        text(&stay.purpose),
        listed([one_line(&stay.host_name), text(&stay.host_address)]),
        written(stay.arrived_on),
        stay.left_on.map_or_default(written),
        text(&stay.notes),
    ];
    debug_assert_eq!(cells.len(), B4.len());
    cells
}

/// Those that are known, with commas between them.
fn listed(texts: [String; 2]) -> String {
    let known: Vec<String> = texts.into_iter().filter(|text| !text.is_empty()).collect();
    known.join(", ")
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::{
        population::{
            books::signers::Signature,
            families::check::{ADDRESS_MAX, NAME_MAX, NOTES_MAX},
            numbers::IdentityNumber,
            stays::PURPOSE_MAX,
        },
        print::{
            Paper, PrintHead,
            overflow::{END, overflowing, runs, text_of_length},
        },
    };

    const PAPERS: [Paper; 2] = [Paper::F4, Paper::A4];

    fn register(stays: &[Stay], paper: Paper) -> Print {
        let head = PrintHead {
            title: "Buku Penduduk Sementara".to_owned(),
            subtitle: Some("Tahun 2026".to_owned()),
            village: "Contoh Makmur Sejahtera".to_owned(),
            district: "Contoh Hilir".to_owned(),
            regency: "Kabupaten Contoh".to_owned(),
            printed_on: date!(2026 - 09 - 30),
            demo: true,
            draft: false,
        };
        let signature = Signature {
            title: "Sekretaris Desa".to_owned(),
            name: Some("Raden Mas Contohadiningrat, S.Sos.".to_owned()),
        };
        let signed = Signed::new(&head, [signature.clone(), signature]);
        let rows: Vec<_> = (1..).zip(stays).map(cells).collect();
        Print {
            layout: Layout::Stays,
            paper,
            head,
            parts: parts(&B4, &rows, None, &signed),
        }
    }

    fn plain() -> Stay {
        Stay {
            name: "Hana Lee".to_owned(),
            sex: Sex::Female,
            identity_number: IdentityNumber::parse("99P1234567"),
            birth_place: Some("Busan".to_owned()),
            birth_date: Some(date!(1975 - 02 - 01)),
            age: None,
            occupation: Some("Peneliti".to_owned()),
            nationality: Citizenship::Wna,
            country_of_origin: Some("Korea Selatan".to_owned()),
            from: Some("Pekanbaru".to_owned()),
            purpose: Some("Penelitian".to_owned()),
            host_name: "Sutrisno".to_owned(),
            host_address: Some("Jl. Melati 7".to_owned()),
            arrived_on: date!(2026 - 08 - 28),
            left_on: Some(date!(2026 - 08 - 30)),
            notes: None,
        }
    }

    #[test]
    fn a_line_has_what_is_known() {
        assert_eq!(
            cells((1, &plain())),
            [
                "1",
                "Hana Lee",
                "",
                "P",
                "99P1234567",
                "Busan, 01-02-1975",
                "Peneliti",
                "",
                "Korea Selatan",
                "Pekanbaru",
                "Penelitian",
                "Sutrisno, Jl. Melati 7",
                "28-08-2026",
                "30-08-2026",
                "",
            ]
        );
        let little = Stay {
            sex: Sex::Male,
            identity_number: None,
            birth_place: None,
            birth_date: None,
            age: Some(0),
            occupation: None,
            nationality: Citizenship::Wni,
            country_of_origin: None,
            from: None,
            purpose: None,
            host_name: "Sutrisno\nJaya".to_owned(),
            host_address: None,
            left_on: None,
            notes: Some("satu\r\n\ndua".to_owned()),
            ..plain()
        };
        assert_eq!(
            cells((2, &little)),
            [
                "2",
                "Hana Lee",
                "L",
                "",
                "",
                "0\u{a0}tahun",
                "-",
                "WNI",
                "",
                "",
                "",
                "Sutrisno Jaya",
                "28-08-2026",
                "",
                "satu dua",
            ]
        );
    }

    /// Everyday words that are wide for their columns.
    #[test]
    fn everything_has_room_on_both_papers() {
        let crowded = Stay {
            name: "Contohadiningrat Sastronegorowati Kusumawardhani".to_owned(),
            identity_number: IdentityNumber::parse("9999998808880888"),
            birth_place: Some("Pematangsiantar".to_owned()),
            birth_date: Some(date!(1980 - 08 - 28)),
            occupation: Some("Pengemudi, wiraswasta".to_owned()),
            country_of_origin: Some("Bosnia dan Herzegovina".to_owned()),
            from: Some("Padangsidimpuan, Kabupaten Contohtimur".to_owned()),
            purpose: Some("Mempersiapkan pernikahan keponakan".to_owned()),
            host_address: Some("Jl. Contohadiningrat 188, RT 003/RW 001".to_owned()),
            notes: Some("Memperpanjang izin tinggal".to_owned()),
            ..plain()
        };
        for paper in PAPERS {
            let print = register(&vec![crowded.clone(); 99], paper);
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
            // Each of these is one run of text, so it is on one line.
            for (text, times) in [
                ("9999998808880888", 99),
                ("28-08-1980", 99),
                ("28-08-2026", 99),
                ("30-08-2026", 99),
                ("Pengemudi, ", 99),
            ] {
                assert_eq!(runs(&print, text), times, "{text} {paper:?}");
            }
        }
        // The headings of a year without a stay.
        assert_eq!(overflowing(&register(&[], Paper::A4)), [""; 0]);
    }

    /// Every text as long as its field can be, each after some ordinary lines so
    /// that it starts low on a page too.
    #[tokio::test]
    async fn the_longest_texts_lose_nothing() {
        let long = |words, length| Some(text_of_length(words, length));
        let all = Stay {
            name: text_of_length("Sri Wahyuni ", NAME_MAX),
            birth_place: long("Kota Baru ", NAME_MAX),
            occupation: long("guru dan petani ", NAME_MAX),
            country_of_origin: long("Pulau Jauh ", NAME_MAX),
            from: long("Desa Sebelah ", ADDRESS_MAX),
            purpose: long("menengok saudara ", PURPOSE_MAX),
            host_name: text_of_length("Sri Wahyuni ", NAME_MAX),
            host_address: long("Jalan Raya ", ADDRESS_MAX),
            notes: long("menunggu surat dari kantor ", NOTES_MAX),
            ..plain()
        };
        // Without a cell so long that its row may go on to the next page.
        let whole = Stay {
            host_address: None,
            notes: None,
            ..all.clone()
        };
        let mut stays = Vec::new();
        for stay in [all, whole] {
            stays.extend(vec![plain(); 17]);
            stays.push(stay);
        }
        let printer = Printer::new().unwrap();
        for paper in PAPERS {
            let print = register(&stays, paper);
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
            let pdf = printer.render(print).await.unwrap();
            let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
            assert_eq!(text.matches(END).count(), 9 + 7, "{paper:?}: {text}");
        }
    }

    /// A word can be as long as its field.
    #[test]
    fn a_word_too_long_for_its_cell_is_broken() {
        let word = |length| text_of_length("Contohadiningrat", length).replace(' ', "");
        let stay = Stay {
            name: word(NAME_MAX),
            birth_place: Some(word(NAME_MAX)),
            occupation: Some(word(NAME_MAX)),
            country_of_origin: Some(word(NAME_MAX)),
            from: Some(word(ADDRESS_MAX)),
            purpose: Some(word(PURPOSE_MAX)),
            host_name: word(NAME_MAX),
            host_address: Some(word(ADDRESS_MAX)),
            notes: Some(word(NOTES_MAX)),
            ..plain()
        };
        for paper in PAPERS {
            let print = register(std::slice::from_ref(&stay), paper);
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
        }
    }

    /// The longest identity number there can be has more signs than a line.
    #[tokio::test]
    async fn the_longest_identity_number_is_broken_without_a_hyphen() {
        let number = "99WMWMWMWMWMWMWMWMWM";
        let stay = Stay {
            identity_number: IdentityNumber::parse(number),
            ..plain()
        };
        let printer = Printer::new().unwrap();
        for paper in PAPERS {
            let print = register(std::slice::from_ref(&stay), paper);
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
            assert_eq!(runs(&print, number), 0, "it is broken: {paper:?}");
            let pdf = printer.render(print).await.unwrap();
            let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
            assert!(!text.contains("W-") && !text.contains("M-"), "{text}");
        }
    }

    /// A long register is laid out in parts, which must read as one.
    #[tokio::test]
    async fn a_register_in_parts_reads_as_one() {
        let stay = |number| Stay {
            name: format!("Tamu {number:03}"),
            ..plain()
        };
        let stays: Vec<Stay> = (1..=500).map(stay).collect();
        let print = register(&stays, Paper::F4);
        assert!(print.parts.len() > 2, "{} parts", print.parts.len());
        let pdf = Printer::new().unwrap().render(print).await.unwrap();
        let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(text.matches("Mengetahui").count(), 1);
        // The lines are numbered on from part to part.
        let mut after = 0;
        for number in 1..=500 {
            let line = format!(" {number} Tamu {number:03} P ");
            let at = text[after..].find(&line);
            after += at.unwrap_or_else(|| panic!("no{line}in its place"));
        }
    }
}
