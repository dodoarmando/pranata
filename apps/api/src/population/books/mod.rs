//! The books of the population as the official forms have them (D-86): what a
//! book holds becomes the cells of its columns, and a layout draws them. The
//! books of a closed month are kept as they were signed (D-82). Each print is
//! recorded (D-88).

use anyhow::Context;
use bytes::Bytes;
use serde::Serialize;
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::{
    access::Mode,
    families::snapshot,
    months::{self, MonthState},
    prints::{Pdf, PrintRecord, record, sex_letter},
    recap::{
        Balance, Four, Month,
        notes::written,
        stored::{Counts, HamletRow, MonthContent, Mutation, Way},
    },
};
use crate::{
    ApiError,
    audit::FieldChange,
    ids::{ResidentId, UserId},
    print::{self, Layout, PART_ROWS, Paper, Print, PrintHead, Printer},
};

pub mod columns;
pub mod register;
mod signers;
pub mod stays;

use columns::{B2, B3, Column};
use signers::{Signature, signatures};
pub use signers::{SignedPaper, SignerChoice, Signers, signers};

/// Which book.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Book {
    /// B.3, the Monthly Recap.
    Recap,
    /// B.2, the Mutation Register.
    Mutations,
}

impl Book {
    /// The word stored in the database.
    const fn as_str(self) -> &'static str {
        match self {
            Self::Recap => "recap",
            Self::Mutations => "mutations",
        }
    }
}

/// A book of one month.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonthBook {
    pub book: Book,
    pub month: Month,
}

impl MonthBook {
    /// Which print the Audit Log says it is.
    const fn kind(self) -> &'static str {
        match self.book {
            Book::Recap => "monthly_recap",
            Book::Mutations => "mutation_register",
        }
    }

    /// Everyone it names. The recap only counts people.
    fn residents(self, content: &MonthContent) -> Vec<ResidentId> {
        let mut residents: Vec<ResidentId> = match self.book {
            Book::Recap => Vec::new(),
            Book::Mutations => content.mutations.iter().map(|line| line.resident).collect(),
        };
        // Someone can come and go in one month.
        residents.sort_unstable_by_key(|resident| resident.0);
        residents.dedup();
        residents
    }

    /// Lay it out. Every print of a month comes from here, whatever its state: a
    /// `draft` says so on every page.
    ///
    /// # Errors
    /// 422 `signer_inactive`; 503 `print_busy`.
    async fn pdf(
        self,
        db: &PgPool,
        printer: &Printer,
        head: PrintHead,
        content: &MonthContent,
        paper: &SignedPaper,
    ) -> Result<Bytes, ApiError> {
        let signed = Signed::new(&head, signatures(db, paper).await?);
        printer
            .render(self.print(head, content, paper.paper, &signed))
            .await
    }

    fn print(
        self,
        head: PrintHead,
        content: &MonthContent,
        paper: Paper,
        signed: &Signed,
    ) -> Print {
        let (layout, parts) = match self.book {
            Book::Recap => {
                let rows: Vec<_> = (1..).zip(&content.rows).map(recap_cells).collect();
                let total = total_cells(&content.total);
                (Layout::Recap, parts(&B3, &rows, Some(&total), signed))
            }
            Book::Mutations => {
                let rows: Vec<_> = (1..).zip(&content.mutations).map(mutation_cells).collect();
                (Layout::Mutations, parts(&B2, &rows, None, signed))
            }
        };
        Print {
            layout,
            paper,
            head,
            parts,
        }
    }

    async fn head(
        self,
        db: &PgPool,
        mode: Mode,
        today: Date,
        draft: bool,
    ) -> anyhow::Result<PrintHead> {
        let title = match self.book {
            Book::Recap => "Buku Rekapitulasi Jumlah Penduduk",
            Book::Mutations => "Buku Mutasi Penduduk Desa",
        };
        let month = self.month.first_day();
        let subtitle = format!("Bulan {} {}", month_name(month), month.year());
        let demo = mode == Mode::Demo;
        let head = print::head(db, title.to_owned(), Some(subtitle), demo, today).await?;
        Ok(PrintHead { draft, ..head })
    }
}

/// A book as it is signed and then kept.
pub(super) struct SignedBook {
    book: Book,
    pdf: Bytes,
    residents: Vec<ResidentId>,
}

/// Lay out both books of `month` for signing. It takes seconds, so nobody calls it
/// while holding the lock.
///
/// # Errors
/// 422 `signer_inactive`; 503 `print_busy`.
pub(super) async fn signed_books(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    today: Date,
    month: Month,
    content: &MonthContent,
    paper: &SignedPaper,
) -> Result<Vec<SignedBook>, ApiError> {
    let mut signed = Vec::new();
    for book in [Book::Recap, Book::Mutations] {
        let of_month = MonthBook { book, month };
        let head = of_month.head(db, mode, today, false).await?;
        signed.push(SignedBook {
            book,
            pdf: of_month.pdf(db, printer, head, content, paper).await?,
            residents: of_month.residents(content),
        });
    }
    Ok(signed)
}

/// Keep the books of a month that is being closed.
pub(super) async fn store_books(
    conn: &mut PgConnection,
    month: Month,
    books: &[SignedBook],
) -> anyhow::Result<()> {
    for signed in books {
        let residents: Vec<Uuid> = signed.residents.iter().map(|id| id.0).collect();
        sqlx::query!(
            "INSERT INTO recap_prints (month, kind, pdf, resident_ids) VALUES ($1, $2, $3, $4)",
            month.first_day(),
            signed.book.as_str(),
            &signed.pdf[..],
            &residents,
        )
        .execute(&mut *conn)
        .await
        .context("storing a print of a month")?;
    }
    Ok(())
}

/// The book as it was signed. `None` while the month is open.
async fn stored_book(
    conn: &mut PgConnection,
    MonthBook { book, month }: MonthBook,
) -> anyhow::Result<Option<SignedBook>> {
    let stored = sqlx::query!(
        "SELECT pdf, resident_ids FROM recap_prints WHERE month = $1 AND kind = $2",
        month.first_day(),
        book.as_str(),
    )
    .fetch_optional(conn)
    .await
    .context("reading a print of a stored month")?;
    Ok(stored.map(|stored| SignedBook {
        book,
        pdf: stored.pdf.into(),
        residents: stored.resident_ids.into_iter().map(ResidentId).collect(),
    }))
}

/// Print a book of one month. While the month is open it is laid out now and
/// says that it is a draft. After that it is the paper that was signed, whatever
/// `paper` asks for.
///
/// # Errors
/// 404 `month_not_found`; for an open month also 422 `signer_inactive` and 503
/// `print_busy`.
pub async fn print_month(
    db: &PgPool,
    printer: &Printer,
    mode: Mode,
    actor: UserId,
    today: Date,
    book: MonthBook,
    paper: &SignedPaper,
) -> Result<Pdf, ApiError> {
    let mut tx = snapshot(db).await?;
    let (bytes, residents) = if let Some(signed) = stored_book(&mut tx, book).await? {
        drop(tx);
        (signed.pdf, signed.residents)
    } else {
        let read = months::read(&mut tx, book.month, today).await?;
        drop(tx);
        if read.line.state != MonthState::Open {
            return Err(anyhow::anyhow!("{} was stored without its prints", book.month).into());
        }
        let head = book.head(db, mode, today, true).await?;
        let pdf = book.pdf(db, printer, head, &read.content, paper).await?;
        (pdf, book.residents(&read.content))
    };

    let month = book.month.first_day().to_string();
    record(
        db,
        actor,
        PrintRecord {
            kind: book.kind(),
            filter: vec![FieldChange::plain("month", Value::Null, month.into())],
            full_numbers: false,
            residents: &residents,
        },
    )
    .await?;
    let name = match book.book {
        Book::Recap => "rekapitulasi-penduduk",
        Book::Mutations => "mutasi-penduduk",
    };
    Ok(Pdf {
        bytes,
        file_name: format!("{name}-{}.pdf", book.month),
    })
}

/// The end of a book: "Mengetahui" and the village head on the left, the place,
/// the date and the village secretary on the right.
#[derive(Debug, Serialize)]
struct Signed {
    place_and_date: String,
    village_head: Signature,
    secretary: Signature,
}

impl Signed {
    fn new(head: &PrintHead, [village_head, secretary]: [Signature; 2]) -> Self {
        let on = head.printed_on;
        Self {
            place_and_date: format!(
                "{}, {} {} {}",
                head.village,
                on.day(),
                month_name(on),
                on.year()
            ),
            village_head,
            secretary,
        }
    }
}

/// A book's table in parts, each with its headings. The total and the signatures
/// end the last one.
fn parts(
    columns: &[Column],
    rows: &[Vec<String>],
    total: Option<&[String]>,
    signed: &Signed,
) -> Vec<Value> {
    // The headings, their numbers, the total and the signatures are rows too.
    let groups = columns.iter().map(|column| column.group.len()).max();
    let around = groups.unwrap_or(0) + 4;
    let mut parts: Vec<Value> = print::parts_of_at_most(PART_ROWS - around, rows);
    let last = parts.len() - 1;
    for (index, part) in parts.iter_mut().enumerate() {
        part["columns"] = json!(columns);
        part["total"] = json!(total.filter(|_| index == last));
        part["signed"] = json!((index == last).then_some(signed));
    }
    parts
}

/// The columns L and P of WNA, then of WNI.
fn four(four: &Four) -> [String; 4] {
    [four.wna_l, four.wna_p, four.wni_l, four.wni_p].map(|count| count.to_string())
}

/// People, then Families, their members without the heads, and people together.
fn balance(balance: &Balance) -> impl Iterator<Item = String> {
    let people = balance.people.sum();
    let families = [balance.families, people - balance.families, people];
    four(&balance.people)
        .into_iter()
        .chain(families.map(|count| count.to_string()))
}

/// Columns 3 to 32 of B.3.
fn count_cells(counts: &Counts) -> impl Iterator<Item = String> {
    balance(&counts.opening)
        .chain(
            [counts.born, counts.arrived, counts.died, counts.left]
                .into_iter()
                .flat_map(|counted| four(&counted)),
        )
        .chain(balance(&counts.closing))
}

fn recap_cells((number, row): (usize, &HamletRow)) -> Vec<String> {
    [number.to_string(), one_line(&row.name)]
        .into_iter()
        .chain(count_cells(&row.counts))
        // They name other Hamlets.
        .chain([one_line(&row.notes.join("; "))])
        .collect()
}

fn total_cells(total: &Counts) -> Vec<String> {
    [String::new(), "Jumlah".to_owned()]
        .into_iter()
        .chain(count_cells(total))
        .chain([String::new()])
        .collect()
}

fn mutation_cells((number, line): (usize, &Mutation)) -> Vec<String> {
    let mut cells = vec![
        number.to_string(),
        one_line(&line.name),
        line.birth_place.as_deref().map_or_default(one_line),
        line.birth_date.map_or_default(written),
        sex_letter(line.sex).to_owned(),
        line.citizenship.label().to_owned(),
    ];
    // A pair of columns for each way, of which one is filled.
    for ways in [&[Way::Born, Way::Arrived][..], &[Way::Left], &[Way::Died]] {
        cells.extend(if ways.contains(&line.way) {
            [
                line.place.as_deref().map_or_default(one_line),
                written(line.on),
            ]
        } else {
            Default::default()
        });
    }
    cells.push(line.notes.join("; "));
    cells
}

/// A text that a User typed, without its line breaks: they would make a row
/// taller than any page.
pub(super) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The month `date` is in, in Indonesian.
const fn month_name(date: Date) -> &'static str {
    use time::Month as Of;
    match date.month() {
        Of::January => "Januari",
        Of::February => "Februari",
        Of::March => "Maret",
        Of::April => "April",
        Of::May => "Mei",
        Of::June => "Juni",
        Of::July => "Juli",
        Of::August => "Agustus",
        Of::September => "September",
        Of::October => "Oktober",
        Of::November => "November",
        Of::December => "Desember",
    }
}

#[cfg(test)]
mod tests {
    use time::macros::date;
    use uuid::Uuid;

    use super::*;
    use crate::{
        population::{
            families::check::{ADDRESS_MAX, NAME_MAX},
            lists::{Citizenship, Sex},
        },
        print::overflow::{END, lines_of, overflowing, runs, text_of_length},
        village::region,
    };

    const MANY: i64 = 8888;
    const PAPERS: [Paper; 2] = [Paper::F4, Paper::A4];

    fn head() -> PrintHead {
        PrintHead {
            title: "Buku".to_owned(),
            subtitle: Some("Bulan September 2026".to_owned()),
            village: "Contoh Makmur Sejahtera".to_owned(),
            district: "Contoh Hilir".to_owned(),
            regency: "Kabupaten Contoh".to_owned(),
            printed_on: date!(2026 - 09 - 30),
            demo: true,
            draft: true,
        }
    }

    fn signed() -> Signed {
        let signature = |name: &str| Signature {
            title: "Plt. Sekretaris Desa Contoh Makmur Sejahtera".to_owned(),
            name: Some(name.to_owned()),
        };
        let name = "Raden Mas Contohadiningrat Sastronegoro, S.Sos., M.Si.";
        Signed::new(&head(), [signature(name), signature(name)])
    }

    /// Hamlets as large as a whole Village, with long names and notes.
    fn crowded() -> MonthContent {
        let four = Four {
            wna_l: MANY,
            wna_p: MANY,
            wni_l: MANY,
            wni_p: MANY,
        };
        let balance = Balance {
            people: four,
            families: MANY,
        };
        let counts = Counts {
            opening: balance,
            born: four,
            arrived: four,
            died: four,
            left: four,
            closing: balance,
        };
        let note = "12 kelahiran tanggal 28-08-2026 baru dicatat".to_owned();
        let row = |notes: usize| HamletRow {
            id: Uuid::nil(),
            name: "Contohrejo Kertanegaraningrat Kidul".to_owned(),
            counts,
            notes: vec![note.clone(); notes],
        };
        let line = Mutation {
            resident: ResidentId(Uuid::nil()),
            name: "Contohadiningrat Sastronegorowati Kusumawardhani binti Contoh".to_owned(),
            birth_place: Some("Kabupaten Kepulauan Contohtimur".to_owned()),
            birth_date: Some(date!(1980 - 08 - 28)),
            sex: Sex::Female,
            citizenship: Citizenship::Wna,
            way: Way::Arrived,
            place: Some("Kecamatan Contohtimur, Kabupaten Kepulauan Contohtimur".to_owned()),
            on: date!(2026 - 08 - 28),
            notes: vec!["Baru dicatat".to_owned(), "Koreksi pencatatan".to_owned()],
        };
        let ways = [Way::Arrived, Way::Left, Way::Died];
        MonthContent {
            rows: [2, 3, 150, 5].map(row).to_vec(),
            total: counts,
            mutations: (0..500)
                .map(|n| Mutation {
                    way: ways[n % 3],
                    ..line.clone()
                })
                .collect(),
        }
    }

    #[test]
    fn a_line_of_the_register_fills_the_columns_of_its_way() {
        let line = crowded().mutations.remove(0);
        for (way, place) in [
            (Way::Born, 7),
            (Way::Arrived, 7),
            (Way::Left, 9),
            (Way::Died, 11),
        ] {
            let line = Mutation {
                way,
                place: Some("Siak".to_owned()),
                ..line.clone()
            };
            let cells = mutation_cells((1, &line));
            assert_eq!(cells.len(), B2.len());
            // By the number of the column.
            for column in 7..=12 {
                let expected = match column {
                    _ if column == place => "Siak",
                    _ if column == place + 1 => "28-08-2026",
                    _ => "",
                };
                assert_eq!(cells[column - 1], expected, "{way:?} in column {column}");
            }
        }
    }

    #[test]
    fn everything_has_room_on_both_papers() {
        for paper in PAPERS {
            for book in [Book::Recap, Book::Mutations] {
                let print = print_of(book, &crowded(), paper);
                assert_eq!(overflowing(&print), [""; 0], "{book:?} {paper:?}");
            }
        }
    }

    fn print_of(book: Book, content: &MonthContent, paper: Paper) -> Print {
        let month = Month::parse("2026-09").unwrap();
        MonthBook { book, month }.print(head(), content, paper, &signed())
    }

    /// Someone who came, left or died, with texts of an everyday length.
    fn plain(way: Way) -> Mutation {
        Mutation {
            name: "Sari".to_owned(),
            birth_place: Some("Siak".to_owned()),
            way,
            place: Some("Pekanbaru".to_owned()),
            notes: Vec::new(),
            ..crowded().mutations.remove(0)
        }
    }

    /// `mutations`, each after some ordinary lines so that it starts low on a
    /// page too.
    fn among_others(mutations: Vec<Mutation>) -> MonthContent {
        let mut lines = Vec::new();
        for line in mutations {
            lines.extend(vec![plain(Way::Arrived); 17]);
            lines.push(line);
        }
        MonthContent {
            mutations: lines,
            ..crowded()
        }
    }

    fn hamlets(names: impl IntoIterator<Item = String>, notes: &[String]) -> MonthContent {
        let row = crowded().rows.remove(0);
        let row = |name| HamletRow {
            name,
            notes: notes.to_vec(),
            ..row.clone()
        };
        MonthContent {
            rows: names.into_iter().map(row).collect(),
            ..crowded()
        }
    }

    const WAYS: [Way; 3] = [Way::Arrived, Way::Left, Way::Died];

    /// Every text as long as its field can be, also one that is mostly line
    /// breaks.
    #[tokio::test]
    async fn the_longest_texts_lose_nothing() {
        let broken = |length: usize| {
            let text = "a\n".repeat((length - END.len()) / 2);
            format!("{text}{END}")
        };
        let mut lines = Vec::new();
        for way in WAYS {
            lines.push(Mutation {
                name: text_of_length("Sri Wahyuni ", NAME_MAX),
                birth_place: Some(text_of_length("Kota Baru ", NAME_MAX)),
                place: Some(text_of_length("Desa Sebelah ", ADDRESS_MAX)),
                ..plain(way)
            });
            lines.push(Mutation {
                name: broken(NAME_MAX),
                birth_place: Some(broken(NAME_MAX)),
                place: Some(broken(ADDRESS_MAX)),
                ..plain(way)
            });
        }
        let mutations = among_others(lines);
        // Three texts in each of the six lines.
        let of_mutations = (Book::Mutations, mutations, 18);

        let names = [
            text_of_length("Dusun Baru ", region::NAME_MAX),
            broken(region::NAME_MAX),
        ];
        // Each name also in the notes of both rows, as people moved there.
        let notes = names
            .clone()
            .map(|name| format!("3 orang pindah ke {name}"));
        let recap = hamlets(names, &vec![notes.join("; "); 5]);
        let of_recap = (Book::Recap, recap, 2 + 2 * 10);

        let printer = Printer::new().unwrap();
        for (book, content, texts) in [of_mutations, of_recap] {
            for paper in PAPERS {
                let print = print_of(book, &content, paper);
                assert_eq!(overflowing(&print), [""; 0], "{book:?} {paper:?}");
                let pdf = printer.render(print).await.unwrap();
                let text = pdf_extract::extract_text_from_mem(&pdf).unwrap();
                assert_eq!(
                    text.matches(END).count(),
                    texts,
                    "{book:?} {paper:?}: {text}"
                );
            }
        }
    }

    /// Names in capitals, as an import brings them, and words as long as their
    /// field.
    #[test]
    fn a_word_too_long_for_its_cell_is_broken() {
        let word = |length| text_of_length("CONTOHADININGRAT", length).replace(' ', "");
        let towns = ["PEMATANGSIANTAR", "PADANGSIDEMPUAN", "KOTAWARINGINTIMUR"];
        let mut lines = Vec::new();
        for way in WAYS {
            lines.extend(towns.map(|town| Mutation {
                name: town.to_owned(),
                birth_place: Some(town.to_owned()),
                place: Some(town.to_owned()),
                ..plain(way)
            }));
            lines.push(Mutation {
                name: word(NAME_MAX),
                birth_place: Some(word(NAME_MAX)),
                place: Some(word(ADDRESS_MAX)),
                ..plain(way)
            });
        }
        // Words of every width around that of the cell.
        let letters = "SUMBERKERTONEGOROWATI";
        let thin = ["", "i", "t", "r", "ii", "c", "it", "a", "ir"];
        let widths = (10..=letters.len())
            .flat_map(|count| thin.map(|more| format!("{}{more}", &letters[..count])));
        let names = widths.chain([word(region::NAME_MAX)]);
        let moved = format!("3 orang pindah ke Dusun {}", word(region::NAME_MAX));
        for (book, content) in [
            (Book::Mutations, among_others(lines.clone())),
            (Book::Recap, hamlets(names, &[moved])),
        ] {
            for paper in PAPERS {
                let mut over = overflowing(&print_of(book, &content, paper));
                over.sort();
                over.dedup();
                assert_eq!(over, [""; 0], "{book:?} {paper:?}");
            }
        }
        // What has room stays whole: the name, the birth place and the place.
        let print = print_of(Book::Mutations, &among_others(lines), Paper::F4);
        assert_eq!(runs(&print, "PEMATANGSIANTAR"), 3 * WAYS.len());
    }

    /// A long book is laid out in parts, which must read as one.
    #[tokio::test]
    async fn a_book_in_parts_reads_as_one() {
        let line = crowded().mutations.remove(0);
        let mutations = (1..=500).map(|number| Mutation {
            name: format!("Warga {number:03}"),
            ..line.clone()
        });
        let content = MonthContent {
            mutations: mutations.collect(),
            ..crowded()
        };
        let book = MonthBook {
            book: Book::Mutations,
            month: Month::parse("2026-09").unwrap(),
        };
        let print = book.print(head(), &content, Paper::F4, &signed());
        assert!(print.parts.len() > 2, "{} parts", print.parts.len());
        let pdf = Printer::new().unwrap().render(print).await.unwrap();
        let pages: Vec<String> = pdf_extract::extract_text_from_mem_by_pages(&pdf)
            .unwrap()
            .iter()
            .map(|page| page.split_whitespace().collect::<Vec<_>>().join(" "))
            .collect();

        for (index, page) in pages.iter().enumerate() {
            for heading in ["Nama lengkap/ panggilan", "Penambahan", "Pengurangan"] {
                assert!(page.contains(heading), "{heading} is missing: {page}");
            }
            assert!(page.contains(" 1 2 3 4 5 6 7 8 9 10 11 12 13 "), "{page}");
            // In the header and across the page.
            assert_eq!(page.matches("KONSEP").count(), 2, "{page}");
            let number = format!("Halaman {} dari {}", index + 1, pages.len());
            assert!(page.contains(&number), "{number} is missing: {page}");
            // Only the last page is signed.
            let signed = index + 1 == pages.len();
            assert_eq!(page.contains("Mengetahui"), signed, "{page}");
        }
        let text = pages.join(" ");
        assert_eq!(text.matches("Mengetahui").count(), 1);
        assert_eq!(text.matches("Buku ").count(), 1, "the title is on one page");
        // The lines are numbered on from part to part.
        let mut after = 0;
        for number in 1..=500 {
            let line = format!(" {number} Warga {number:03} ");
            let at = text[after..].find(&line);
            after += at.unwrap_or_else(|| panic!("no{line}in its place"));
        }
    }

    #[test]
    fn whoever_is_not_there_leaves_a_line_to_sign_on() {
        let content = MonthContent {
            mutations: Vec::new(),
            ..crowded()
        };
        let [mut one, mut none] = [signed(), signed()];
        one.secretary.name = None;
        none.secretary.name = None;
        none.village_head.name = None;
        for (signed, lines) in [(signed(), 0), (one, 1), (none, 2)] {
            for book in [Book::Recap, Book::Mutations] {
                let month = Month::parse("2026-09").unwrap();
                let print = MonthBook { book, month }.print(head(), &content, Paper::F4, &signed);
                assert_eq!(lines_of(&print, 60.0), lines, "{book:?}");
            }
        }
    }
}
