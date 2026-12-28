//! The Resident Register, B.1 (D-62): who lives in the Village, a Hamlet or an
//! RT on the day of printing, one Family after the other, with every number in
//! full. It is never stored.

use anyhow::Context;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{Signed, SignedPaper, columns::B1, month_name, one_line, signers::signatures};
use crate::{
    ApiError,
    audit::FieldChange,
    ids::{RegionUnitId, ResidentId, UserId},
    population::{
        access::Mode,
        families::snapshot,
        lists::{
            Citizenship, Education, MaritalStatus, Occupation, Reads, Relationship, Religion, Sex,
        },
        places,
        prints::{Pdf, PrintRecord, record, sex_letter, whole_place},
        progress::rt_place,
        recap::notes::written,
    },
    print::{self, Layout, PART_ROWS, Print, Printer, blocks_in_parts},
};

/// Whose lines a register has.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RegisterScope {
    // With braces, so that serde refuses an id here too.
    Village {},
    Hamlet {
        #[schema(value_type = Uuid)]
        id: RegionUnitId,
    },
    Rt {
        #[schema(value_type = Uuid)]
        id: RegionUnitId,
    },
}

/// How a Resident Register is asked for.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegisterInput {
    pub scope: RegisterScope,
    /// Every Family on a page of its own, as the instructions of the form ask.
    #[serde(default)]
    pub family_per_page: bool,
    /// The paper and who signs.
    #[serde(default)]
    pub signed: SignedPaper,
}

/// Print the Resident Register as the Residents stand now, before the lock and
/// after it, with every NIK and family card number. Whether `actor` may see the
/// numbers is the caller's to check.
///
/// # Errors
/// 404 `region_unit_not_found`; 422 `signer_inactive`; 503 `print_busy`.
pub async fn print_register(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    actor: UserId,
    today: Date,
    input: &RegisterInput,
) -> Result<Pdf, ApiError> {
    let mut tx = snapshot(db).await?;
    let hamlet_term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_one(&mut *tx)
        .await
        .context("reading the Hamlet term")?;
    let scope = scope_words(&mut tx, input.scope, &hamlet_term).await?;
    let (families, residents) = on_paper(&mut tx, input.scope, &hamlet_term).await?;
    drop(tx);

    let subtitle = format!(
        "{scope}, per {} {} {}",
        today.day(),
        month_name(today),
        today.year()
    );
    let title = "Buku Induk Penduduk".to_owned();
    let head = print::head(db, title, Some(subtitle), mode == Mode::Demo, today).await?;
    let signed = Signed::new(&head, signatures(db, &input.signed).await?);
    let bytes = printer
        .render(Print {
            layout: Layout::Register,
            paper: input.signed.paper,
            head,
            parts: parts(&families, input.family_per_page, &signed),
        })
        .await?;

    let filter = match input.scope {
        RegisterScope::Village {} => None,
        RegisterScope::Hamlet { id } => Some(("hamlet_id", id)),
        RegisterScope::Rt { id } => Some(("rt_id", id)),
    };
    record(
        db,
        actor,
        PrintRecord {
            kind: "resident_register",
            filter: filter
                .map(|(field, id)| FieldChange::plain(field, Value::Null, json!(id)))
                .into_iter()
                .collect(),
            full_numbers: true,
            residents: &residents,
        },
    )
    .await?;
    Ok(Pdf {
        bytes,
        file_name: "buku-induk-penduduk.pdf".to_owned(),
    })
}

/// The scope as the line under the title.
async fn scope_words(
    conn: &mut PgConnection,
    scope: RegisterScope,
    hamlet_term: &str,
) -> Result<String, ApiError> {
    Ok(match scope {
        RegisterScope::Village {} => "Seluruh desa".to_owned(),
        RegisterScope::Hamlet { id } => {
            let name = sqlx::query_scalar!(
                r#"SELECT name AS "name!" FROM region_units WHERE id = $1 AND level = 'hamlet'"#,
                id.0
            )
            .fetch_optional(conn)
            .await
            .context("reading a Hamlet")?
            .ok_or(ApiError::NotFound("region_unit_not_found"))?;
            format!("{hamlet_term} {name}")
        }
        RegisterScope::Rt { id } => whole_place(hamlet_term, &rt_place(conn, id).await?),
    })
}

/// The lines of everyone living in the scope, Family by Family as one walks
/// through the Village, the head first, and who they are.
async fn on_paper(
    conn: &mut PgConnection,
    scope: RegisterScope,
    hamlet_term: &str,
) -> anyhow::Result<(Vec<Family>, Vec<ResidentId>)> {
    let (hamlet, rt) = match scope {
        RegisterScope::Village {} => (None, None),
        RegisterScope::Hamlet { id } => (Some(id.0), None),
        RegisterScope::Rt { id } => (None, Some(id.0)),
    };
    // A Family without an address, or a head, comes after the others of its RT.
    let rows = sqlx::query!(
        "SELECT r.id, r.family_id, r.name, r.sex, r.marital_status, r.birth_place,
                r.birth_date, r.religion, r.education, r.occupation, r.reads,
                r.citizenship, r.relationship, r.nik, r.notes,
                f.card_number, f.address, f.rt_id
         FROM families f
         JOIN residents r ON r.family_id = f.id AND r.state = 'active'
         JOIN region_units rt ON rt.id = f.rt_id
         LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
         JOIN region_units h ON h.id = COALESCE(rw.parent_id, rt.parent_id)
         LEFT JOIN residents head
             ON head.family_id = f.id AND head.relationship = 'head' AND head.state = 'active'
         WHERE ($1::uuid IS NULL OR h.id = $1) AND ($2::uuid IS NULL OR rt.id = $2)
         ORDER BY h.position, h.id, rw.number, rt.number,
                  lower(f.address) COLLATE natural_order, lower(head.name), f.id,
                  (r.relationship = 'head') DESC, r.position, r.id",
        hamlet,
        rt
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the residents of the register")?;
    let rts: Vec<Uuid> = rows.iter().map(|row| row.rt_id).collect();
    let places = places(conn, &rts).await?;

    let residents = rows.iter().map(|row| ResidentId(row.id)).collect();
    let mut families: Vec<Family> = Vec::new();
    let mut family = None;
    for (number, row) in (1..).zip(rows) {
        if family != Some(row.family_id) {
            family = Some(row.family_id);
            families.push(Vec::new());
        }
        let place = places.get(&row.rt_id).context("an RT has no place")?;
        let rw = place.rw.map(|rw| format!("/RW {rw:03}"));
        let street = row.address.map(|street| format!("{street}, "));
        let line = Line {
            name: row.name,
            sex: Sex::from_word(&row.sex).context("unknown stored sex")?,
            // A word of a newer release is left out (D-50).
            marital_status: row
                .marital_status
                .and_then(|w| MaritalStatus::from_word(&w)),
            birth_place: row.birth_place,
            birth_date: row.birth_date,
            religion: row.religion.and_then(|w| Religion::from_word(&w)),
            education: row.education.and_then(|w| Education::from_word(&w)),
            occupation: row.occupation.and_then(Occupation::new),
            reads: row.reads.and_then(|w| Reads::from_word(&w)),
            citizenship: row.citizenship.and_then(|w| Citizenship::from_word(&w)),
            address: format!(
                "{}RT {:03}{}, {hamlet_term} {}",
                street.unwrap_or_default(),
                place.rt,
                rw.unwrap_or_default(),
                place.hamlet
            ),
            relationship: Relationship::from_word(&row.relationship).unwrap_or(Relationship::Other),
            nik: row.nik,
            card_number: row.card_number,
            notes: row.notes,
        };
        families
            .last_mut()
            .context("a line without a Family")?
            .push(cells(number, line));
    }
    Ok((families, residents))
}

/// Column 4 of the form.
fn status_code(status: Option<MaritalStatus>, sex: Sex) -> &'static str {
    use MaritalStatus::{Divorced, Ended, Married, Single, Widowed};
    match status {
        None => "",
        Some(Married) => "K",
        Some(Single) => "BK",
        Some(Divorced | Widowed | Ended) => match sex {
            Sex::Female => "JD",
            Sex::Male => "DD",
        },
    }
}

/// Column 10.
const fn script_code(reads: Reads) -> &'static str {
    match reads {
        Reads::L => "L",
        Reads::D => "D",
        Reads::A => "A",
        Reads::Al => "AL",
        Reads::Ad => "AD",
        Reads::Ald => "ALD",
    }
}

/// Column 13, where a relationship without a code of the form is written out.
const fn position_code(relationship: Relationship) -> &'static str {
    match relationship {
        Relationship::Head => "KK",
        Relationship::Wife => "Ist",
        Relationship::Child => "AK",
        Relationship::Helper => "Pemb",
        other => other.label(),
    }
}

/// One person as the register has them.
#[cfg_attr(test, derive(Clone))]
struct Line {
    name: String,
    sex: Sex,
    marital_status: Option<MaritalStatus>,
    birth_place: Option<String>,
    birth_date: Option<Date>,
    religion: Option<Religion>,
    education: Option<Education>,
    occupation: Option<Occupation>,
    reads: Option<Reads>,
    citizenship: Option<Citizenship>,
    address: String,
    relationship: Relationship,
    nik: Option<String>,
    card_number: Option<String>,
    notes: Option<String>,
}

/// A cell for each column of [`B1`]. What is not known stays empty.
fn cells(number: usize, line: Line) -> Vec<String> {
    let word = |word: Option<&str>| word.unwrap_or_default().to_owned();
    let cells = vec![
        number.to_string(),
        one_line(&line.name),
        sex_letter(line.sex).to_owned(),
        status_code(line.marital_status, line.sex).to_owned(),
        line.birth_place.as_deref().map_or_default(one_line),
        line.birth_date.map_or_default(written),
        word(line.religion.map(Religion::label)),
        word(line.education.map(Education::label)),
        word(line.occupation.map(Occupation::label)),
        word(line.reads.map(script_code)),
        word(line.citizenship.map(Citizenship::label)),
        one_line(&line.address),
        position_code(line.relationship).to_owned(),
        line.nik.unwrap_or_default(),
        line.card_number.unwrap_or_default(),
        line.notes.as_deref().map_or_default(one_line),
    ];
    debug_assert_eq!(cells.len(), B1.len());
    cells
}

/// The cells of a Family's lines.
type Family = Vec<Vec<String>>;

/// The families in parts, each with the tables that the layout draws: one for
/// all its lines, or with `family_per_page` one for each Family, each on a page
/// of its own. A Family is in two parts only when it is larger than one.
fn parts(families: &[Family], family_per_page: bool, signed: &Signed) -> Vec<Value> {
    // A table starts with its group, its headings and their numbers, and the
    // signatures are a row too.
    const HEADINGS: usize = 3;
    let most_lines = PART_ROWS - HEADINGS - 1;
    let chunks: Vec<&[Vec<String>]> = families
        .iter()
        .flat_map(|family| family.chunks(most_lines))
        .collect();
    let parts = if family_per_page {
        blocks_in_parts(PART_ROWS - 1, &chunks, |chunk| HEADINGS + chunk.len())
    } else {
        blocks_in_parts(most_lines, &chunks, |chunk| chunk.len())
    };
    let last = parts.len() - 1;
    parts
        .into_iter()
        .enumerate()
        .map(|(index, chunks)| {
            // Without anybody there is still one table, which says so.
            let tables: Vec<Vec<&Vec<String>>> = if family_per_page && !chunks.is_empty() {
                chunks.iter().map(|chunk| chunk.iter().collect()).collect()
            } else {
                vec![chunks.iter().copied().flatten().collect()]
            };
            json!({
                "columns": B1,
                "tables": tables,
                "signed": (index == last).then_some(signed),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;
    use crate::{
        population::{
            books::signers::Signature,
            families::check::{ADDRESS_MAX, NAME_MAX, NOTES_MAX},
        },
        print::{
            Paper, PrintHead,
            overflow::{overflowing, runs},
        },
    };

    #[test]
    fn column_4_says_married_or_not_or_widowed_by_sex() {
        use MaritalStatus::{Divorced, Ended, Married, Single, Widowed};
        for (status, male, female) in [
            (Some(Married), "K", "K"),
            (Some(Single), "BK", "BK"),
            (Some(Divorced), "DD", "JD"),
            (Some(Widowed), "DD", "JD"),
            // Janda/Duda, as an import sets it.
            (Some(Ended), "DD", "JD"),
            (None, "", ""),
        ] {
            assert_eq!(status_code(status, Sex::Male), male, "{status:?}");
            assert_eq!(status_code(status, Sex::Female), female, "{status:?}");
        }
    }

    #[test]
    fn column_10_has_the_forms_codes_of_the_scripts() {
        let codes = Reads::ALL.map(script_code);
        assert_eq!(codes, ["L", "D", "A", "AL", "AD", "ALD"]);
    }

    #[test]
    fn column_13_has_the_forms_codes_and_words_for_the_others() {
        use Relationship::*;
        for (relationship, code) in [
            (Head, "KK"),
            (Wife, "Ist"),
            (Child, "AK"),
            (Helper, "Pemb"),
            (Husband, "Suami"),
            (ChildInLaw, "Menantu"),
            (Grandchild, "Cucu"),
            (Parent, "Orang Tua"),
            (ParentInLaw, "Mertua"),
            (Relative, "Famili Lain"),
            (Other, "Lainnya"),
        ] {
            assert_eq!(position_code(relationship), code, "{relationship:?}");
        }
    }

    fn head() -> PrintHead {
        PrintHead {
            title: "Buku Induk Penduduk".to_owned(),
            subtitle: Some("Dusun Contohrejo, per 30 September 2026".to_owned()),
            village: "Contoh Makmur Sejahtera".to_owned(),
            district: "Contoh Hilir".to_owned(),
            regency: "Kabupaten Contoh".to_owned(),
            printed_on: date!(2026 - 09 - 30),
            demo: true,
            draft: false,
        }
    }

    fn signed() -> Signed {
        let signature = Signature {
            title: "Sekretaris Desa".to_owned(),
            name: Some("Raden Mas Contohadiningrat, S.Sos.".to_owned()),
        };
        Signed::new(&head(), [signature.clone(), signature])
    }

    fn families_of(sizes: &[usize]) -> Vec<Family> {
        let line = |_| vec![String::new(); 16];
        sizes.iter().map(|&n| (0..n).map(line).collect()).collect()
    }

    /// How many lines each table of each part holds.
    fn held(parts: &[Value]) -> Vec<Vec<usize>> {
        let tables = |part: &Value| {
            let tables = part["tables"].as_array().unwrap().iter();
            tables
                .map(|table| table.as_array().unwrap().len())
                .collect()
        };
        parts.iter().map(tables).collect()
    }

    #[test]
    fn a_family_is_in_two_parts_only_when_it_is_larger_than_one() {
        // With the headings and the signatures a part holds 246 lines.
        let most = PART_ROWS - 4;
        let cut = |sizes: &[usize]| held(&parts(&families_of(sizes), false, &signed()));
        assert_eq!(cut(&[200, 46, 1]), [[246], [1]]);
        assert_eq!(cut(&[200, 47]), [[200], [47]]);
        assert_eq!(cut(&[1, most + 10, 3]), [[1], [most], [13]]);
        // Nobody: one table without a line, which says so.
        assert_eq!(cut(&[]), [[0]]);
    }

    #[test]
    fn each_family_can_have_a_table_of_its_own() {
        let cut = |sizes: &[usize]| held(&parts(&families_of(sizes), true, &signed()));
        assert_eq!(cut(&[2, 3]), [[2, 3]]);
        // Each table has three rows of headings.
        assert_eq!(cut(&[120, 123, 1]), vec![vec![120, 123], vec![1]]);
        assert_eq!(cut(&[]), [[0]]);
    }

    #[test]
    fn only_the_last_part_is_signed() {
        let parts = parts(&families_of(&[200, 200, 200]), false, &signed());
        let signed: Vec<bool> = parts.iter().map(|part| !part["signed"].is_null()).collect();
        assert_eq!(signed, [false, false, true]);
    }

    /// Everyday words that are wide for their columns.
    const TOWNS: [&str; 3] = [
        "Kabupaten Kepulauan Contohtimur",
        "Pematangsiantar",
        "Padangsidimpuan",
    ];
    const NOTES: [&str; 4] = [
        "Penyandang keterangan yang panjang",
        "Kependudukan",
        "Kewarganegaraan",
        "Meninggalkan",
    ];

    /// A long register is laid out in parts, which must read as one.
    #[tokio::test]
    async fn a_register_in_parts_reads_as_one() {
        // 125 Families of four.
        let line = |number: usize| {
            let person = Line {
                name: format!("Warga {number:03}"),
                ..plain(number)
            };
            cells(number, person)
        };
        let families: Vec<Family> = (0..125)
            .map(|family| (1..=4).map(|member| line(family * 4 + member)).collect())
            .collect();
        let printer = Printer::new().unwrap();
        for family_per_page in [false, true] {
            let print = Print {
                layout: Layout::Register,
                paper: Paper::F4,
                head: head(),
                parts: parts(&families, family_per_page, &signed()),
            };
            assert!(print.parts.len() > 2, "{} parts", print.parts.len());
            let pdf = printer.render(print).await.unwrap();
            let pages: Vec<String> = pdf_extract::extract_text_from_mem_by_pages(&pdf)
                .unwrap()
                .iter()
                .map(|page| page.split_whitespace().collect::<Vec<_>>().join(" "))
                .collect();
            if family_per_page {
                assert_eq!(pages.len(), families.len());
            }

            for (index, page) in pages.iter().enumerate() {
                for heading in ["Nomor urut", "Tempat & tanggal lahir", "Nomor KK"] {
                    assert!(page.contains(heading), "{heading} is missing: {page}");
                }
                assert!(
                    page.contains(" 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 "),
                    "{page}"
                );
                let number = format!("Halaman {} dari {}", index + 1, pages.len());
                assert!(page.contains(&number), "{number} is missing: {page}");
                // Only the last page is signed.
                let signed = index + 1 == pages.len();
                assert_eq!(page.contains("Mengetahui"), signed, "{page}");
            }
            let text = pages.join(" ");
            assert_eq!(text.matches("Mengetahui").count(), 1);
            assert_eq!(text.matches("Buku Induk").count(), 1);
            // The lines are numbered on from part to part.
            let mut after = 0;
            for number in 1..=500 {
                let line = format!(" {number} Warga {number:03} ");
                let at = text[after..].find(&line);
                after += at.unwrap_or_else(|| panic!("no{line}in its place"));
            }
        }
    }

    /// The widest words of every list, whole numbers and long names.
    fn crowded() -> Vec<Family> {
        let line = |number: usize| {
            let occupation = i16::try_from(number % 99).unwrap() + 1;
            cells(
                number + 8000,
                Line {
                    name: "Contohadiningrat Sastronegorowati Kusumawardhani".to_owned(),
                    sex: Sex::Female,
                    marital_status: Some(MaritalStatus::Ended),
                    birth_place: Some(TOWNS[number % TOWNS.len()].to_owned()),
                    birth_date: Some(date!(1980 - 08 - 28)),
                    religion: Some(Religion::ALL[number % Religion::ALL.len()]),
                    education: Some(Education::ALL[number % Education::ALL.len()]),
                    occupation: Occupation::new(occupation),
                    reads: Some(Reads::Ald),
                    citizenship: Some(Citizenship::Wni),
                    address: "Jl. Contohadiningrat 188, RT 003/RW 001, Dusun Contohrejo".to_owned(),
                    relationship: Relationship::ALL[number % Relationship::ALL.len()],
                    nik: Some("9999998808880888".to_owned()),
                    card_number: Some("9999998888888888".to_owned()),
                    notes: Some(NOTES[number % NOTES.len()].to_owned()),
                },
            )
        };
        vec![(0..99).map(line).collect()]
    }

    /// The word each long text ends with, short enough for the narrowest column.
    const END: &str = "Tamat";

    /// `words` over and over, `length` characters that end in [`END`].
    fn text_of_length(words: &str, length: usize) -> String {
        let body = length - END.len() - 1;
        let text: String = words.chars().cycle().take(body).collect();
        format!("{text} {END}")
    }

    fn plain(number: usize) -> Line {
        Line {
            name: "Sari".to_owned(),
            sex: Sex::Female,
            marital_status: Some(MaritalStatus::Single),
            birth_place: Some("Siak".to_owned()),
            birth_date: Some(date!(1980 - 08 - 28)),
            religion: Some(Religion::ALL[0]),
            education: Some(Education::ALL[0]),
            occupation: Occupation::new(1),
            reads: Some(Reads::L),
            citizenship: Some(Citizenship::Wni),
            address: "Jl. Melati 7, RT 003/RW 001, Dusun Mawar".to_owned(),
            relationship: Relationship::Child,
            nik: Some(format!("999999880888{number:04}")),
            card_number: Some("9999998888888888".to_owned()),
            notes: None,
        }
    }

    /// Every free text as long as it may be, and notes of many lines, each
    /// after some ordinary lines so that they start low on a page too.
    fn longest() -> Vec<Family> {
        let words = "warga pindahan dari desa sebelah menunggu surat ";
        let long = [
            Line {
                notes: Some(text_of_length(words, NOTES_MAX)),
                ..plain(0)
            },
            Line {
                notes: Some(format!("{}{END}", "a\n".repeat(70))),
                ..plain(0)
            },
            Line {
                notes: Some(format!("{}{END}", "ya\r\n".repeat(70))),
                ..plain(0)
            },
            Line {
                name: text_of_length("Sri Wahyuni ", NAME_MAX),
                birth_place: Some(text_of_length("Kota Baru ", NAME_MAX)),
                address: format!(
                    "{}, RT 003/RW 001, Dusun Mawar",
                    text_of_length("Jalan Raya ", ADDRESS_MAX)
                ),
                ..plain(0)
            },
        ];
        let mut lines = Vec::new();
        for line in long {
            lines.extend((0..17).map(plain));
            lines.push(line);
        }
        let lines = (1..).zip(lines);
        vec![lines.map(|(number, line)| cells(number, line)).collect()]
    }

    #[tokio::test]
    async fn the_longest_texts_lose_nothing() {
        let printer = Printer::new().unwrap();
        for paper in [Paper::F4, Paper::A4] {
            for family_per_page in [false, true] {
                let print = Print {
                    layout: Layout::Register,
                    paper,
                    head: head(),
                    parts: parts(&longest(), family_per_page, &signed()),
                };
                let mut over = overflowing(&print);
                over.sort();
                over.dedup();
                assert_eq!(over, [""; 0], "{paper:?}");
                let pdf = printer.render(print).await.unwrap();
                let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
                // The notes, the three of many lines included, and the name,
                // the birth place and the address.
                assert_eq!(text.matches(END).count(), 6, "{paper:?}: {text}");
            }
        }
    }

    /// A word can be as long as its field.
    #[test]
    fn a_word_too_long_for_its_cell_is_broken() {
        let word = |length| text_of_length("Contohadiningrat", length).replace(' ', "");
        let line = Line {
            name: word(NAME_MAX),
            birth_place: Some(word(NAME_MAX)),
            address: word(ADDRESS_MAX),
            notes: Some(word(NOTES_MAX)),
            ..plain(0)
        };
        for paper in [Paper::F4, Paper::A4] {
            let print = Print {
                layout: Layout::Register,
                paper,
                head: head(),
                parts: parts(&[vec![cells(1, line.clone())]], false, &signed()),
            };
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
        }
    }

    /// A hyphen would read as a part of a phone or passport number.
    #[tokio::test]
    async fn a_number_too_long_for_its_cell_is_broken_without_a_hyphen() {
        let phone = "081299991234567";
        let line = Line {
            notes: Some(format!("Telepon {phone}")),
            ..plain(0)
        };
        let printer = Printer::new().unwrap();
        for paper in [Paper::F4, Paper::A4] {
            let print = Print {
                layout: Layout::Register,
                paper,
                head: head(),
                parts: parts(&[vec![cells(1, line.clone())]], false, &signed()),
            };
            assert_eq!(overflowing(&print), [""; 0], "{paper:?}");
            assert_eq!(runs(&print, phone), 0, "it is broken: {paper:?}");
            let pdf = printer.render(print).await.unwrap();
            let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
            let joined: String = text.split_whitespace().collect();
            assert!(joined.contains(phone), "{paper:?}: {text}");
        }
    }

    #[test]
    fn a_line_break_prints_as_a_space() {
        let line = Line {
            name: "Sari\nDewi".to_owned(),
            birth_place: Some("Kota\r\nBaru".to_owned()),
            notes: Some("satu\n\ndua\u{2028}tiga".to_owned()),
            ..plain(0)
        };
        let cells = cells(1, line);
        assert_eq!(cells[1], "Sari Dewi");
        assert_eq!(cells[4], "Kota Baru");
        assert_eq!(cells[15], "satu dua tiga");
    }

    #[test]
    fn everything_has_room_on_both_papers() {
        for paper in [Paper::F4, Paper::A4] {
            for family_per_page in [false, true] {
                let print = Print {
                    layout: Layout::Register,
                    paper,
                    head: head(),
                    parts: parts(&crowded(), family_per_page, &signed()),
                };
                let mut over = overflowing(&print);
                over.sort();
                over.dedup();
                assert_eq!(over, [""; 0], "{paper:?}");
                // A number is one run of text, so it is on one line.
                for number in ["9999998808880888", "9999998888888888", "28-08-1980"] {
                    assert_eq!(runs(&print, number), 99, "{number} {paper:?}");
                }
                // A town of an everyday length is not broken.
                for town in &TOWNS[1..] {
                    assert_eq!(runs(&print, town), 33, "{town} {paper:?}");
                }
                // Neither is a word that only reaches into the edge of its cell.
                // The run of a line ends with the space it broke at.
                assert_eq!(runs(&print, "Penyandang "), 25, "{paper:?}");
            }
        }
    }
}
