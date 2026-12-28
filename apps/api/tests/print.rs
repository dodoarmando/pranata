//! The print engine (D-85 to D-87), with the sample layout.

mod common;

use common::{assert_golden, pdf_text};
use pranata::print::{
    Layout, PART_ROWS, Paper, Print, PrintHead, Printer, head, parts_of, parts_of_blocks,
};
use pranata::region_codes::VillageCode;
use pranata::village::{self, SetupChoices};
use sqlx::PgPool;
use time::{Date, Month};

fn printed_on() -> Date {
    Date::from_calendar_date(2026, Month::November, 25).unwrap()
}

fn print_of(names: &[String]) -> Print {
    let rows: Vec<Vec<String>> = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let mut row = vec!["-".to_owned(); 16];
            row[0] = (index + 1).to_string();
            row[1].clone_from(name);
            row
        })
        .collect();
    Print {
        layout: Layout::Sample,
        paper: Paper::default(),
        head: PrintHead {
            title: "Contoh Daftar Warga".to_owned(),
            subtitle: Some("Dusun Contoh".to_owned()),
            village: "Contoh".to_owned(),
            district: "Contoh Hilir".to_owned(),
            regency: "Kabupaten Contoh".to_owned(),
            printed_on: printed_on(),
            demo: false,
            draft: false,
        },
        parts: parts_of(&rows),
    }
}

/// `count` numbered rows.
fn sample(count: usize) -> Print {
    let names: Vec<String> = (1..=count)
        .map(|row| format!("WARGA {row} CONTOH"))
        .collect();
    print_of(&names)
}

fn sample_named(name: &str) -> Print {
    print_of(&[name.to_owned()])
}

async fn render(print: Print) -> Vec<u8> {
    Printer::new()
        .unwrap()
        .render(print)
        .await
        .unwrap()
        .to_vec()
}

#[tokio::test]
async fn a_long_print_is_one_document_with_its_pages_counted() {
    let pages = pdf_text(&render(sample(600)).await);
    let total = pages.len();
    assert!(total > 3);
    for (index, page) in pages.iter().enumerate() {
        assert!(
            page.contains(&format!("Halaman {} dari {total}", index + 1)),
            "{page}"
        );
        assert!(page.contains("Dicetak 25-11-2026"), "{page}");
        assert!(page.contains("Nama lengkap"), "no table header: {page}");
        assert!(!page.contains("DATA CONTOH"), "{page}");
    }
    let all = pages.join("\n");
    for row in 1..=600 {
        assert!(
            all.contains(&format!("WARGA {row} ")),
            "row {row} is missing"
        );
    }
    assert_eq!(all.matches("Contoh Daftar Warga").count(), 1);
}

#[tokio::test]
async fn a_name_is_printed_as_it_is() {
    for name in [
        "Nur'aini #2",
        "*Siti* _Aminah_",
        "$x$ <label> @ref",
        r#"\ #panic("x")"#,
    ] {
        let pdf = render(sample_named(name)).await;
        assert!(pdf_text(&pdf).join("").contains(name), "{name}");
    }
}

#[tokio::test]
async fn a_demo_print_says_so_on_every_page() {
    let mut print = sample(300);
    print.head.demo = true;
    let pages = pdf_text(&render(print).await);
    assert!(pages.len() > 1);
    for page in pages {
        assert!(page.contains("DATA CONTOH"), "{page}");
    }
}

#[tokio::test]
async fn a_draft_says_so_across_every_page_and_in_its_header() {
    let mut print = sample(300);
    print.head.draft = true;
    print.head.demo = true;
    let pages = pdf_text(&render(print).await);
    assert!(pages.len() > 1);
    for page in pages {
        assert_eq!(page.matches("KONSEP").count(), 2, "{page}");
        assert!(page.contains("DATA CONTOH"), "{page}");
    }
}

#[test]
fn rows_are_cut_into_parts_a_print_can_afford() {
    let rows: Vec<usize> = (0..=2 * PART_ROWS).collect();
    let parts = parts_of(&rows);
    let sizes: Vec<usize> = parts
        .iter()
        .map(|part| part["rows"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, [PART_ROWS, PART_ROWS, 1]);
    assert_eq!(parts[1]["rows"][0], PART_ROWS);
}

#[test]
fn blocks_fill_a_part_without_being_cut() {
    // Each block is as many rows as its number says.
    let sizes = |blocks: &[usize]| -> Vec<Vec<usize>> {
        parts_of_blocks(blocks, |rows| *rows)
            .iter()
            .map(|part| serde_json::from_value(part["blocks"].clone()).unwrap())
            .collect()
    };
    assert_eq!(sizes(&[100, 150, 1]), [vec![100, 150], vec![1]]);
    assert_eq!(sizes(&[100, 151, 99]), [vec![100], vec![151, 99]]);
    // One that no part holds has its own.
    assert_eq!(
        sizes(&[1, PART_ROWS + 1, 1]),
        [vec![1], vec![PART_ROWS + 1], vec![1]]
    );
    assert_eq!(sizes(&[]), [Vec::<usize>::new()]);
}

#[tokio::test]
async fn an_empty_list_prints_its_head_and_no_row() {
    let pages = pdf_text(&render(sample(0)).await);
    assert_eq!(pages.len(), 1);
    assert!(pages[0].contains("Contoh Daftar Warga"), "{}", pages[0]);
    assert!(pages[0].contains("Nama lengkap"), "{}", pages[0]);
    assert!(pages[0].contains("Halaman 1 dari 1"), "{}", pages[0]);
}

/// Width and height of the first page, in whole millimetres.
async fn first_page_mm(paper: Paper) -> (i64, i64) {
    let mut print = sample(1);
    print.paper = paper;
    let pdf = lopdf::Document::load_mem(&render(print).await).unwrap();
    let page = pdf.get_pages()[&1];
    let media_box = pdf
        .get_dictionary(page)
        .unwrap()
        .get(b"MediaBox")
        .unwrap()
        .as_array()
        .unwrap();
    let mm = |index: usize| {
        let points = f64::from(media_box[index].as_float().unwrap());
        #[allow(clippy::cast_possible_truncation)]
        let mm = (points * 25.4 / 72.0).round() as i64;
        mm
    };
    (mm(2), mm(3))
}

#[tokio::test]
async fn paper_is_f4_unless_a4_is_asked_for() {
    assert_eq!(first_page_mm(Paper::default()).await, (330, 215));
    assert_eq!(first_page_mm(Paper::A4).await, (297, 210));
}

#[tokio::test]
async fn the_sample_print_reads_as_before() {
    assert_golden("sample", &render(sample(3)).await);
}

#[sqlx::test]
async fn the_head_of_a_print_names_the_village(pool: PgPool) {
    let code = VillageCode::parse("14.05.03.2002").unwrap();
    let village = village::init(&pool, &code, &SetupChoices::default(), None)
        .await
        .unwrap();
    let head = head(&pool, "Buku".to_owned(), None, true, printed_on())
        .await
        .unwrap();
    assert_eq!(head.title, "Buku");
    assert_eq!(head.subtitle, None);
    assert_eq!(
        (head.village, head.district, head.regency),
        (village.name, village.district, village.regency)
    );
    assert_eq!(head.printed_on, printed_on());
    assert!(head.demo);
}
