//! Taking Families over from a file (D-79). Each case of `prodeskel.xls` is
//! told in `tools/import-fixtures/build.py`.

mod common;
mod population_harness;

use axum::http::StatusCode;
use population_harness::{
    CARD, Harness, IMPORT_CHECK, Reply, SUTRISNO, Session, assert_problem, import_file,
    import_fixture as fixture,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

/// The columns of Prodeskel's list that Pranata reads.
const COLUMNS: [&str; 17] = [
    "RW",
    "RT",
    "Dusun",
    "Alamat",
    "Kode Keluarga",
    "Nama Kepala Keluarga",
    "NIK",
    "Nama Anggota Keluarga",
    "Jenis Kelamin",
    "Hubungan",
    "Tempat Lahir",
    "Tanggal Lahir",
    "Status",
    "Agama",
    "Kewarganegaraan",
    "Pendidikan",
    "Pekerjaan",
];

/// One row of a sheet, every cell a text.
fn row_of<T: AsRef<str>>(cells: &[T]) -> String {
    let cells: String = cells
        .iter()
        .map(|cell| [CELL.0, cell.as_ref(), CELL.1].concat())
        .collect();
    ["<row>", &cells, "</row>"].concat()
}

/// What stands around the text of a cell.
const CELL: (&str, &str) = (
    r#"<c t="inlineStr"><is><t xml:space="preserve">"#,
    "</t></is></c>",
);

/// Prodeskel's list as an `.xlsx`, for the cases that `prodeskel.xls` has not.
struct Workbook(Vec<Vec<String>>);

impl Workbook {
    /// Each row is an RT of RW 1, the card number, the NIK, the name, the sex,
    /// the relationship and the birth date.
    fn new(rows: &[[&str; 7]]) -> Self {
        let mut head = "";
        let rows = rows
            .iter()
            .map(|&[rt, card, nik, name, sex, relationship, born]| {
                if relationship == "Kepala Keluarga" {
                    head = name;
                }
                [
                    "1",
                    rt,
                    "MAWAR",
                    "",
                    card,
                    head,
                    nik,
                    name,
                    sex,
                    relationship,
                    "",
                    born,
                    "",
                    "",
                    "",
                    "",
                    "",
                ]
                .map(str::to_owned)
                .to_vec()
            });
        Self(rows.collect())
    }

    fn bytes(&self) -> Vec<u8> {
        let rows: String = self.0.iter().map(|row| row_of(row)).collect();
        population_harness::xlsx(&(row_of(&COLUMNS) + &rows))
    }
}

async fn check(h: &Harness, session: &Session, choices: Value) -> Reply {
    import_file(
        h,
        session,
        IMPORT_CHECK,
        &fixture("prodeskel.xls"),
        Some(&choices),
    )
    .await
}

fn assert_ok(reply: &Reply) {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

fn assert_file_error(reply: &Reply, code: &str) {
    assert_problem(reply, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        reply.body["errors"],
        json!([{"field": "file", "code": code}])
    );
}

/// `(head_name, codes)` of every refused Family, in the order of the file.
fn refused(report: &Value) -> Vec<(&str, Vec<&str>)> {
    report["refused"]
        .as_array()
        .unwrap()
        .iter()
        .map(|family| {
            let codes = family["problems"].as_array().unwrap().iter();
            (
                family["head_name"].as_str().unwrap_or("-"),
                codes.map(|line| line["code"].as_str().unwrap()).collect(),
            )
        })
        .collect()
}

/// `(name, code)` of every note, in the order of the file.
fn notes(report: &Value) -> Vec<(&str, &str)> {
    report["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["name"].as_str().unwrap_or("-"),
                line["code"].as_str().unwrap(),
            )
        })
        .collect()
}

fn counts(report: &Value) -> [u64; 5] {
    [
        report["people"].as_u64().unwrap(),
        report["families"].as_u64().unwrap(),
        report["ready"].as_u64().unwrap(),
        report["already_recorded"].as_u64().unwrap(),
        report["refused"].as_array().unwrap().len() as u64,
    ]
}

async fn count(pool: &PgPool, table: &'static str) -> i64 {
    let query = match table {
        "families" => "SELECT count(*) FROM families",
        "residents" => "SELECT count(*) FROM residents",
        "population_state" => "SELECT count(*) FROM population_state",
        "imports" => "SELECT count(*) FROM audit_entries WHERE action = 'import'",
        _ => panic!("no query for {table}"),
    };
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

/// What is wrong in the file.
fn assert_table(report: &Value) {
    assert_eq!(report["layout"], "prodeskel");
    assert_eq!(counts(report), [34, 15, 10, 0, 5]);
    assert_eq!(
        notes(report),
        [
            // B
            ("SUMINAH", "nik_digits"),
            ("AGUS", "nik_digits"),
            // C and D
            ("SLAMET", "nik_twice"),
            ("SLAMET RIYADI", "nik_twice"),
            // E
            ("SRI WAHYUNI", "nik_is_card_number"),
            // F
            ("HARTONO", "card_number_digits"),
            // J
            ("ZAINAL", "nik_birth_date"),
            ("MARLINA", "nik_sex"),
            // K
            ("ROSMAWATI", "birth_date_unreadable"),
            ("FITRI", "birth_date_future"),
            // L
            ("DARMAWAN", "hamlet_differs"),
        ]
    );
    assert_eq!(
        refused(report),
        [
            ("NURHAYATI", vec!["head_missing"]),
            ("BAMBANG", vec!["head_twice"]),
            ("RUSLAN", vec!["rt_unknown"]),
            ("MULYADI", vec!["relationship_unknown"]),
            ("TARNO", vec!["two_places"]),
        ]
    );
    assert_eq!(
        report["words"],
        json!([
            {"list": "relationship", "text": "Sepupu Jauh", "people": 1, "suggested": null},
            {"list": "occupation", "text": "Pawang Hujan", "people": 1, "suggested": null},
        ])
    );
}

#[sqlx::test]
async fn a_check_tells_every_problem_and_writes_nothing(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let reply = check(&h, &admin, json!([])).await;
    assert_ok(&reply);
    assert_table(&reply.body);
    for table in ["families", "residents", "population_state", "imports"] {
        assert_eq!(count(&h.pool, table).await, 0, "{table}");
    }

    // Row 2 is the first person, as the spreadsheet counts.
    assert_eq!(
        reply.body["notes"][0],
        json!({"row": 7, "name": "SUMINAH", "code": "nik_digits"})
    );
    assert_eq!(
        reply.body["refused"][2]["problems"],
        json!([{"row": 22, "name": "RUSLAN", "code": "rt_unknown"}])
    );
}

#[sqlx::test]
async fn a_refused_family_comes_with_what_the_file_holds(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let report = check(&h, &admin, json!([])).await.body;
    let g = &report["refused"][0];
    assert_eq!(g["row"], 18);
    assert_eq!(g["place"], "RT 002 RW 001 MAWAR");
    assert_eq!(
        g["draft"],
        json!({
            "rt_id": h.rt(1, 2).await,
            "card_number": "9999990101200007",
            "address": "JL. MELATI 7",
            "members": [
                {
                    "nik": "9999995909770016", "name": "NURHAYATI", "sex": "female",
                    "relationship": "wife", "birth_date": "1977-09-19",
                    "birth_place": "PEKANBARU", "citizenship": "wni", "religion": "islam",
                    "education": "senior", "occupation": 9, "marital_status": "married",
                    "reads": null, "father_name": null, "mother_name": null, "notes": null,
                },
                {
                    "nik": "9999990303050017", "name": "ILHAM", "sex": "male",
                    "relationship": "child", "birth_date": "2005-03-03",
                    "birth_place": "PEKANBARU", "citizenship": "wni", "religion": "islam",
                    "education": "primary_unfinished", "occupation": 3,
                    "marital_status": "single",
                    "reads": null, "father_name": null, "mother_name": null, "notes": null,
                },
            ],
        })
    );
    // I: no such RT. N: a relationship nobody matched. O: two places.
    let [i, n, o] = [2, 3, 4].map(|at| &report["refused"][at]);
    assert_eq!(i["place"], "RT 009 RW 001 MAWAR");
    assert_eq!(i["draft"]["rt_id"], Value::Null);
    assert_eq!(n["draft"]["members"][1]["relationship"], Value::Null);
    assert_eq!(o["place"], "RT 001 RW 001 MAWAR / RT 002 RW 001 MAWAR");
    assert_eq!(o["draft"]["rt_id"], Value::Null);
    assert_eq!(o["draft"]["members"].as_array().unwrap().len(), 2);
}

#[sqlx::test]
async fn a_choice_must_be_of_its_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for choices in [
        json!([{"list": "relationship", "text": "Sepupu Jauh", "value": "cousin"}]),
        json!([{"list": "occupation", "text": "Pawang Hujan", "value": "100"}]),
        json!([{"list": "hamlet", "text": "Mawwar", "value": Uuid::new_v4()}]),
        json!([{"list": "colour", "text": "a", "value": "b"}]),
        json!("relationship"),
    ] {
        let reply = check(&h, &admin, choices.clone()).await;
        assert_problem(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            reply.body["errors"],
            json!([{"field": "choices", "code": "invalid"}]),
            "{choices}"
        );
    }
}

/// Titles are found wherever they stand and however they are written.
#[sqlx::test]
async fn the_columns_of_a_file_are_found_by_title(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut titles = COLUMNS;
    titles.reverse();
    let mut person = [
        "1",
        "3",
        "MAWAR",
        "JL. MELATI 7",
        CARD,
        "SUTRISNO",
        SUTRISNO,
        "SUTRISNO",
        "LAKI-LAKI",
        "KEPALA KELUARGA",
        "PEKANBARU",
        "12/03/1980",
        "KAWIN",
        "ISLAM",
        "WNI",
        "TAMAT SD",
        "TNI",
    ];
    person.reverse();
    let lower = titles.map(str::to_lowercase);
    let send = |rows: String| {
        let file = population_harness::xlsx(&rows);
        let (h, admin) = (&h, &admin);
        async move { import_file(h, admin, IMPORT_CHECK, &file, None).await }
    };
    let reply = send(row_of(&lower) + &row_of(&person)).await;
    assert_ok(&reply);
    assert_eq!(counts(&reply.body), [1, 1, 1, 0, 0], "{}", reply.body);
    assert_eq!(notes(&reply.body), []);

    // "Pekerjaan" stands first.
    let reply = send(row_of(&titles[1..]) + &row_of(&person[1..])).await;
    assert_file_error(&reply, "columns_missing");
    let reply = send(row_of(&["Nama", "Alamat"]) + &row_of(&["SUTRISNO", "JL. MELATI 7"])).await;
    assert_file_error(&reply, "layout_unknown");
    let number = row_of(&titles)
        + &row_of(&person).replace(
            &[CELL.0, CARD, CELL.1].concat(),
            &["<c><v>", CARD, "</v></c>"].concat(),
        );
    assert_file_error(&send(number).await, "number_stored_as_number");
}

#[sqlx::test]
async fn a_file_with_too_many_rows_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let row = ["1", "", "", "SITI", "P", "Kepala Keluarga", ""];
    let mut file = Workbook::new(&vec![row; 30_001]);
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file.bytes(), None).await;
    assert_file_error(&reply, "too_many_rows");
    file.0.pop();
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file.bytes(), None).await;
    assert_ok(&reply);
    assert_eq!(reply.body["people"], 30_000);
    // Neighbours with one head are one Family, of far too many.
    assert_eq!(
        refused(&reply.body),
        [("SITI", vec!["too_many_members", "head_twice"])]
    );
}
