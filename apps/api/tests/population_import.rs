//! Taking Families over from a file (D-79). Each case of `prodeskel.xls` is
//! told in `tools/import-fixtures/build.py`.

mod common;
mod population_harness;

use axum::http::{Method, StatusCode};
use population_harness::{
    CARD, FAMILIES, Harness, IMPORT, IMPORT_CHECK, Reply, SUTRISNO, Session, WAGIYEM, add,
    assert_problem, child, family, import_file, import_fixture as fixture,
};
use pranata::population::{access::Mode, state::begin_write};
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

    fn set(&mut self, row: usize, column: &str, text: &str) {
        let column = COLUMNS.iter().position(|title| *title == column).unwrap();
        text.clone_into(&mut self.0[row][column]);
    }

    fn bytes(&self) -> Vec<u8> {
        let rows: String = self.0.iter().map(|row| row_of(row)).collect();
        population_harness::xlsx(&(row_of(&COLUMNS) + &rows))
    }
}

fn workbook(rows: &[[&str; 7]]) -> Vec<u8> {
    Workbook::new(rows).bytes()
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

async fn take(h: &Harness, session: &Session, choices: Value) -> Reply {
    import_file(
        h,
        session,
        IMPORT,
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

/// The Family of the person with this name, as its form gets it.
async fn form_of(h: &Harness, session: &Session, name: &str) -> Value {
    let family: Uuid = sqlx::query_scalar("SELECT family_id FROM residents WHERE name = $1")
        .bind(name)
        .fetch_one(&h.pool)
        .await
        .unwrap_or_else(|error| panic!("looking for {name}: {error}"));
    h.form(session, &json!(family)).await
}

/// One field of every member.
fn each<'a>(form: &'a Value, field: &str) -> Vec<&'a Value> {
    form["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|member| &member[field])
        .collect()
}

/// What is wrong in the file, told the same by the check and the take-over.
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
async fn a_take_over_records_the_families_that_are_ready(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let reply = take(&h, &admin, json!([])).await;
    assert_ok(&reply);
    assert_table(&reply.body);
    assert_eq!(count(&h.pool, "families").await, 10);
    assert_eq!(count(&h.pool, "residents").await, 25);

    let a = form_of(&h, &admin, "SUTRISNO").await;
    assert_eq!(a["rt_id"], json!(h.rt(1, 3).await));
    assert_eq!(a["card_number"], CARD);
    assert_eq!(a["address"], "JL. MELATI 7");
    assert_eq!(each(&a, "relationship"), ["head", "wife", "child", "child"]);
    let mut wagiyem = a["members"][1].clone();
    assert!(wagiyem["id"].take().is_string());
    assert_eq!(
        wagiyem,
        json!({
            "id": null, "nik": WAGIYEM, "name": "WAGIYEM", "sex": "female",
            "relationship": "wife", "birth_date": "1983-07-15", "birth_place": "PEKANBARU",
            "citizenship": "wni", "religion": "islam", "education": "senior",
            "occupation": 2, "marital_status": "married", "reads": null,
            "father_name": null, "mother_name": null, "notes": null,
        })
    );

    // B, at the same RT, though its Hamlet is spelled in another way.
    let b = form_of(&h, &admin, "PONIMAN").await;
    assert_eq!(b["rt_id"], a["rt_id"]);
    assert_eq!(
        each(&b, "nik"),
        [&json!("9999990205750005"), &Value::Null, &Value::Null]
    );
    for (head, card) in [
        ("SLAMET", "9999990101200003"),
        ("SLAMET RIYADI", "9999990101200004"),
    ] {
        let form = form_of(&h, &admin, head).await;
        assert_eq!(form["card_number"], card);
        assert_eq!(form["members"][0]["nik"], Value::Null, "{head}");
        assert_ne!(form["members"][1]["nik"], Value::Null, "{head}");
    }
    let e = form_of(&h, &admin, "JUMADI").await;
    assert_eq!(e["card_number"], "9999990101200005");
    assert_eq!(e["members"][1]["nik"], Value::Null);
    let f = form_of(&h, &admin, "HARTONO").await;
    assert_eq!(f["card_number"], Value::Null);
    assert_eq!(f["members"].as_array().unwrap().len(), 3);

    let j = form_of(&h, &admin, "ZAINAL").await;
    assert_eq!(j["members"][0]["birth_date"], "1979-05-19");
    assert_eq!(j["members"][0]["nik"], "9999991805790021");
    assert_eq!(j["members"][1]["sex"], "female");
    assert_eq!(j["members"][1]["nik"], "9999992212810022");
    let mismatched: Vec<String> =
        sqlx::query_scalar("SELECT name FROM residents WHERE nik_mismatch ORDER BY name")
            .fetch_all(&h.pool)
            .await
            .unwrap();
    assert_eq!(mismatched, ["MARLINA", "ZAINAL"]);

    let k = form_of(&h, &admin, "SYAFRUDIN").await;
    assert_eq!(
        each(&k, "birth_date"),
        [&json!("1973-10-01"), &Value::Null, &Value::Null]
    );
    let l = form_of(&h, &admin, "DARMAWAN").await;
    assert_eq!(l["rt_id"], json!(h.rt(1, 1).await));
    let m = form_of(&h, &admin, "SUMARNI").await;
    assert_eq!(m["members"][0]["marital_status"], "ended");
    assert_eq!(m["members"][0]["occupation"], Value::Null);
    assert_eq!(m["members"][1]["education"], "primary");
}

#[sqlx::test]
async fn a_take_over_is_recorded_once_and_names_nobody(pool: PgPool) {
    let logs = common::capture_logs();
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    assert_ok(&take(&h, &admin, json!([])).await);

    let (id, summary, changes, residents): (String, String, Value, Vec<Uuid>) = sqlx::query_as(
        "SELECT object_id, summary, changes, resident_ids FROM audit_entries
         WHERE action = 'import' AND object_type = 'resident_import'",
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert!(id.parse::<Uuid>().is_ok());
    assert_eq!(summary, "Imported residents from a file");
    assert_eq!(
        changes,
        json!([
            {"field": "layout", "before": null, "after": "prodeskel"},
            {"field": "families", "before": null, "after": 10},
            {"field": "people", "before": null, "after": 25},
        ])
    );
    let mut stored: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM residents")
        .fetch_all(&h.pool)
        .await
        .unwrap();
    let mut recorded = residents;
    stored.sort_unstable();
    recorded.sort_unstable();
    assert_eq!(recorded, stored);
    // Not one entry per Family beside it.
    let others: Vec<_> = common::audit_log(&h.pool)
        .await
        .into_iter()
        .filter(|(_, object, ..)| object == "family" || object == "resident")
        .collect();
    assert_eq!(others, []);

    let log = logs.text();
    for secret in [CARD, SUTRISNO, "SUTRISNO", "NURHAYATI", "MELATI 7"] {
        assert!(!log.contains(secret), "{secret} is in the log");
    }
}

#[sqlx::test]
async fn a_choice_says_what_a_word_means(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    // Spelled as another row might.
    let choices = json!([
        {"list": "relationship", "text": "SEPUPU  JAUH", "value": "relative"},
        {"list": "occupation", "text": "Pawang Hujan", "value": "99"},
    ]);
    let reply = check(&h, &admin, choices.clone()).await;
    assert_ok(&reply);
    assert_eq!(counts(&reply.body), [34, 15, 11, 0, 4]);
    assert_eq!(reply.body["words"], json!([]));

    assert_ok(&take(&h, &admin, choices.clone()).await);
    let n = form_of(&h, &admin, "MULYADI").await;
    assert_eq!(each(&n, "relationship"), ["head", "relative"]);
    let m = form_of(&h, &admin, "SUMARNI").await;
    assert_eq!(m["members"][0]["occupation"], 99);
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

#[sqlx::test]
async fn a_file_that_cannot_be_read_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let whole = fixture("prodeskel.xls");
    for path in [IMPORT_CHECK, IMPORT] {
        for (file, code) in [
            (fixture("prodeskel-numbers.xls"), "number_stored_as_number"),
            (b"RW,RT,Dusun\n1,3,MAWAR\n".to_vec(), "file_unreadable"),
            (whole[..whole.len() / 2].to_vec(), "file_unreadable"),
            (Vec::new(), "required"),
        ] {
            let reply = import_file(&h, &admin, path, &file, None).await;
            assert_file_error(&reply, code);
        }
        let huge = vec![0; 10 * 1024 * 1024 + 1];
        let reply = import_file(&h, &admin, path, &huge, None).await;
        assert_problem(&reply, StatusCode::PAYLOAD_TOO_LARGE, "file_too_large");
        let reply = h.post(path, &admin, json!({})).await;
        assert_file_error(&reply, "invalid_multipart");
    }
    assert_eq!(count(&h.pool, "families").await, 0);
}

/// The library copies a shared text into every cell. The file is read in a
/// process of its own, so that costs the server no memory and nobody a restart.
#[sqlx::test]
async fn a_small_file_that_asks_for_much_memory_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let file = fixture("prodeskel-shared-text.xls");
    assert!(file.len() < 1_000_000);
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file, None).await;
    assert_file_error(&reply, "file_too_complex");
    // The most this process ever held, the other tests in it included.
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let peak = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .and_then(|peak| peak.trim().strip_suffix(" kB"))
        .and_then(|peak| peak.parse::<u64>().ok())
        .unwrap();
    assert!(peak < 600_000, "{peak} kB");
    assert_ok(&check(&h, &admin, json!([])).await);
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
    let names: Vec<String> = (0..30_001).map(|n| format!("SITI {n}")).collect();
    let rows: Vec<_> = names
        .iter()
        .map(|name| ["1", "", "", name, "P", "Kepala Keluarga", ""])
        .collect();
    let mut file = Workbook::new(&rows);
    for row in 0..rows.len() {
        file.set(row, "Nama Kepala Keluarga", "SITI");
    }
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file.bytes(), None).await;
    assert_file_error(&reply, "too_many_rows");
    file.0.pop();
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file.bytes(), None).await;
    assert_ok(&reply);
    assert_eq!(reply.body["people"], 30_000);
    // Neighbours with one head are one Family, of far too many.
    let refused = refused(&reply.body);
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].1[..2], ["too_many_members", "head_twice"]);
}

#[sqlx::test]
async fn the_same_file_twice_records_nobody_twice(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    assert_ok(&take(&h, &admin, json!([])).await);
    for reply in [
        check(&h, &admin, json!([])).await,
        take(&h, &admin, json!([])).await,
    ] {
        assert_ok(&reply);
        assert_eq!(counts(&reply.body), [34, 15, 0, 10, 5]);
        // What was left empty the first time is for the Family's own screen.
        assert_eq!(notes(&reply.body), []);
        assert_eq!(reply.body["words"].as_array().unwrap().len(), 1);
    }
    assert_eq!(count(&h.pool, "families").await, 10);
    assert_eq!(count(&h.pool, "residents").await, 25);
    assert_eq!(count(&h.pool, "imports").await, 1);
}

/// Without its numbers, a Family is known by its head's name and birth date.
#[sqlx::test]
async fn a_family_without_numbers_is_not_recorded_twice(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let rows = [
        [
            "1",
            "",
            "",
            "SITI  AMINAH",
            "Perempuan",
            "Kepala Keluarga",
            "01/02/1980",
        ],
        [
            "1",
            "",
            "_12",
            "ANI",
            "Perempuan",
            "Anak Kandung",
            "03/04/2009",
        ],
        // The same name at another RT, with another birth date.
        [
            "2",
            "0",
            "0",
            "SITI AMINAH",
            "Perempuan",
            "Kepala Keluarga",
            "05/06/1991",
        ],
    ];
    let file = workbook(&rows);
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_ok(&reply);
    assert_eq!(counts(&reply.body), [3, 2, 2, 0, 0]);
    assert_eq!(notes(&reply.body), [("ANI", "nik_digits")]);
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_eq!(counts(&reply.body), [3, 2, 0, 2, 0]);
    assert_eq!(count(&h.pool, "residents").await, 3);
}

#[sqlx::test]
async fn a_family_typed_before_is_left_alone(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut typed = family(&h).await;
    typed["address"] = "Jl. Kenanga 1".into();
    h.save(&admin, &typed).await;

    let reply = take(&h, &admin, json!([])).await;
    assert_eq!(counts(&reply.body), [34, 15, 9, 1, 5]);
    let a = form_of(&h, &admin, "Sutrisno").await;
    assert_eq!(a["address"], "Jl. Kenanga 1");
    assert_eq!(a["members"].as_array().unwrap().len(), 2);
}

/// Typed without the card, but with every NIK that the file has.
#[sqlx::test]
async fn a_family_is_known_by_its_niks(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let file = workbook(&[
        [
            "3",
            CARD,
            SUTRISNO,
            "SUTRISNO",
            "L",
            "Kepala Keluarga",
            "12/03/1980",
        ],
        ["3", CARD, WAGIYEM, "WAGIYEM", "P", "Istri", "15/07/1983"],
        ["3", CARD, "", "BUDI", "L", "Anak Kandung", "04/09/2010"],
    ]);
    let mut typed = family(&h).await;
    typed["card_number"] = Value::Null;
    h.save(&admin, &typed).await;
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_eq!(counts(&reply.body), [3, 1, 0, 1, 0]);
}

#[sqlx::test]
async fn a_nik_of_another_family_refuses_the_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut typed = family(&h).await;
    typed["card_number"] = Value::Null;
    typed["members"][0]["nik"] = Value::Null;
    typed["members"][0]["name"] = "Supardi".into();
    h.save(&admin, &typed).await;

    let reply = take(&h, &admin, json!([])).await;
    assert_eq!(counts(&reply.body), [34, 15, 9, 0, 6]);
    let a = &reply.body["refused"][0];
    assert_eq!(
        a["problems"],
        json!([{"row": 3, "name": "WAGIYEM", "code": "nik_recorded"}])
    );
}

/// Staff typed the Family before its numbers were known: nothing but the
/// head's name and birth date can tell, so a person decides.
#[sqlx::test]
async fn a_head_typed_without_a_nik_is_not_recorded_again(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut typed = family(&h).await;
    typed["card_number"] = Value::Null;
    for member in typed["members"].as_array_mut().unwrap() {
        member["nik"] = Value::Null;
    }
    h.save(&admin, &typed).await;
    let reply = take(&h, &admin, json!([])).await;
    assert_eq!(counts(&reply.body), [34, 15, 9, 0, 6]);
    assert_eq!(refused(&reply.body)[0], ("SUTRISNO", vec!["head_recorded"]));

    // A namesake born on the same day, whose NIK is another, is someone else.
    sqlx::query("UPDATE residents SET nik = '9999991203809999' WHERE name = 'Sutrisno'")
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = check(&h, &admin, json!([])).await;
    assert_eq!(counts(&reply.body), [34, 15, 1, 9, 5]);
}

/// One row of a [`Workbook`] at RT 3.
fn row<'a>(
    card: &'a str,
    nik: &'a str,
    name: &'a str,
    role: &'a str,
    born: &'a str,
) -> [&'a str; 7] {
    ["3", card, nik, name, "L", role, born]
}

const HEAD: &str = "Kepala Keluarga";
const CHILD: &str = "Anak Kandung";
/// Card numbers that nobody has yet.
const NEW_CARD: &str = "9999990101200041";
const OTHER_CARD: &str = "9999990101200042";

async fn take_rows(h: &Harness, session: &Session, rows: &[[&str; 7]]) -> Value {
    let reply = import_file(h, session, IMPORT, &workbook(rows), None).await;
    assert_ok(&reply);
    reply.body
}

/// Cases P to T of the second fixture.
#[sqlx::test]
async fn who_stands_in_the_file_twice_is_not_recorded_twice(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let file = fixture("prodeskel-repeats.xls");
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_ok(&reply);
    let report = &reply.body;
    assert_eq!(counts(report), [16, 9, 2, 0, 7]);
    let twice = ["family_twice", "person_twice", "person_twice"];
    assert_eq!(
        refused(report),
        [
            // P
            ("HASAN", vec!["person_twice"]),
            ("YUSUF", vec!["person_twice"]),
            // Q
            ("HERMAN", twice.to_vec()),
            ("HERMAN", twice.to_vec()),
            // R
            ("DULLAH", vec!["family_twice"]),
            ("DULLAH", vec!["family_twice"]),
            // The line of totals, whose numbers are numbers.
            (
                "-",
                vec![
                    "rt_unknown",
                    "name_missing",
                    "sex_unknown",
                    "relationship_unknown",
                    "card_number_digits",
                    "nik_digits",
                    "birth_date_missing",
                ]
            ),
        ]
    );
    // Staff take him out of one Family and save both.
    for (family, member) in [(0, 2), (1, 0)] {
        let yusuf = &report["refused"][family]["draft"]["members"][member];
        assert_eq!(yusuf["name"], "YUSUF");
        assert_eq!(yusuf["nik"], "9999990808960103");
    }
    assert_eq!(
        report["notes"],
        json!([
            // S
            {"row": 14, "name": "RAHMAT", "code": "row_repeated"},
            // T
            {"row": 17, "name": "NURDIN", "code": "birth_date_missing"},
            {"row": 18, "name": "ASMAWATI", "code": "cell_unreadable"},
        ])
    );
    let s = form_of(&h, &admin, "SOFYAN").await;
    assert_eq!(each(&s, "name"), ["SOFYAN", "RAHMAT"]);
    assert_eq!(s["members"][1]["nik"], "9999991704070109");
    let t = form_of(&h, &admin, "NURDIN").await;
    assert_eq!(t["members"][1]["occupation"], Value::Null);

    // The same file again changes nothing.
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_eq!(counts(&reply.body), [16, 9, 0, 2, 7]);
}

/// The row that has the NIK is kept, and two NIKs are two people.
#[sqlx::test]
async fn repeated_rows_are_one_person_unless_their_niks_differ(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (one, other) = ("9999990409100003", "9999990409100004");
    let born = "04/09/2010";
    let report = take_rows(
        &h,
        &admin,
        &[
            row(CARD, SUTRISNO, "SUTRISNO", HEAD, "12/03/1980"),
            row(CARD, "", "BUDI", "Anak", born),
            row(CARD, one, "Budi", CHILD, born),
            row(CARD, other, "BUDI", CHILD, born),
        ],
    )
    .await;
    assert_eq!(counts(&report), [3, 1, 1, 0, 0]);
    assert_eq!(notes(&report), [("BUDI", "row_repeated")]);
    let form = form_of(&h, &admin, "SUTRISNO").await;
    assert_eq!(each(&form, "nik"), [SUTRISNO, one, other]);
}

/// A NIK alone does not make a Family the recorded one.
#[sqlx::test]
async fn a_family_that_shares_a_nik_is_not_the_recorded_one(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    h.save(&admin, &family(&h).await).await;
    let wagiyem = |role| row(NEW_CARD, WAGIYEM, "WAGIYEM", role, "15/07/1983");
    for (rows, who) in [
        // The only usable NIK of three is the son's, recorded elsewhere.
        (
            vec![
                row(NEW_CARD, "_123", "PAIMAN", HEAD, "01/01/1950"),
                row(NEW_CARD, "_456", "PAINEM", "Istri", "02/02/1952"),
                row(NEW_CARD, WAGIYEM, "TARJO", CHILD, "15/07/1983"),
            ],
            "PAIMAN",
        ),
        // She heads a Family of her own now.
        (
            vec![wagiyem(HEAD), row(NEW_CARD, "", "ANI", CHILD, "15/07/2013")],
            "WAGIYEM",
        ),
        // Everyone and the head agree, but not the number of the card.
        (
            vec![
                row(NEW_CARD, SUTRISNO, "SUTRISNO", HEAD, "12/03/1980"),
                wagiyem("Istri"),
            ],
            "SUTRISNO",
        ),
        // Her NIK is a card number in the file too.
        (
            vec![
                row(NEW_CARD, "", "PAIMAN", HEAD, "01/01/1950"),
                wagiyem("Istri"),
                row(WAGIYEM, "", "JOKO", HEAD, "03/03/1960"),
            ],
            "PAIMAN",
        ),
    ] {
        let reply = import_file(&h, &admin, IMPORT_CHECK, &workbook(&rows), None).await;
        let report = reply.body;
        assert_eq!(report["already_recorded"], 0, "{who}");
        let refused = refused(&report);
        assert_eq!(refused.len(), 1, "{who}");
        assert_eq!(refused[0].0, who);
        assert!(refused[0].1.contains(&"nik_recorded"), "{refused:?}");
    }
}

/// Being recorded comes before standing in the file twice.
#[sqlx::test]
async fn a_recorded_person_is_not_recorded_again_from_two_rows(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    h.save(&admin, &family(&h).await).await;
    for name in ["WAGIYEM", "SOMEONE ELSE"] {
        let report = take_rows(
            &h,
            &admin,
            &[
                row(CARD, SUTRISNO, "SUTRISNO", HEAD, "12/03/1980"),
                row(CARD, WAGIYEM, "WAGIYEM", "Istri", "15/07/1983"),
                row(NEW_CARD, WAGIYEM, name, HEAD, "15/07/1983"),
            ],
        )
        .await;
        assert_eq!(counts(&report), [3, 2, 0, 1, 1]);
        assert_eq!(refused(&report)[0].0, name);
        assert!(refused(&report)[0].1.contains(&"nik_recorded"));
    }
    assert_eq!(count(&h.pool, "residents").await, 2);
}

/// Namesakes born on one day are two people when their NIKs say so.
#[sqlx::test]
async fn heads_whose_niks_differ_are_two_people(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let born = "12/03/1980";
    let report = take_rows(
        &h,
        &admin,
        &[
            row(NEW_CARD, SUTRISNO, "SUTRISNO", HEAD, born),
            row(OTHER_CARD, "9999991203800002", "SUTRISNO", HEAD, born),
        ],
    )
    .await;
    assert_eq!(counts(&report), [2, 2, 2, 0, 0]);
}

/// The file has no birth date and no number. Staff type the date afterwards,
/// and the same file comes again.
#[sqlx::test]
async fn a_head_whose_birth_date_was_typed_since_is_not_recorded_again(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for (born, card) in [("31/02/1980", ""), ("", NEW_CARD)] {
        let name = format!("SITI {}", card.len());
        let rows = [
            row("", "", &name, HEAD, born),
            row("", "", "ANI", CHILD, "03/04/2009"),
        ];
        let report = take_rows(&h, &admin, &rows).await;
        assert_eq!(counts(&report)[2..], [1, 0, 0]);
        let mut form = form_of(&h, &admin, &name).await;
        form["members"][0]["birth_date"] = "1980-02-01".into();
        let path = format!("{FAMILIES}/{}", form["id"].as_str().unwrap());
        assert_ok(&h.put(&path, &admin, form).await);

        // The card may be known by now, which the RT's own head does not have.
        let rows = [
            row(card, "", &name, HEAD, born),
            row(card, "", "ANI", CHILD, "03/04/2009"),
        ];
        let report = take_rows(&h, &admin, &rows).await;
        assert_eq!(counts(&report)[2..], [0, 0, 1], "{report}");
        assert!(refused(&report)[0].1.contains(&"head_recorded"));
        for table in ["DELETE FROM residents", "DELETE FROM families"] {
            sqlx::query(table).execute(&h.pool).await.unwrap();
        }
    }
}

/// D-76 warns about the same name and birth date on the family screen.
#[sqlx::test]
async fn someone_without_a_nik_who_may_be_there_twice_is_pointed_out(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let nik = "9999990409100003";
    let born = "04/09/2010";
    // In two Families of the file, as the child of one and head of the other.
    let rows = |second| {
        [
            row(CARD, SUTRISNO, "SUTRISNO", HEAD, "12/03/1980"),
            row(CARD, nik, "BUDI", CHILD, born),
            row(NEW_CARD, second, "Budi", HEAD, born),
        ]
    };
    let file = workbook(&rows("9999990409100004"));
    let differ = import_file(&h, &admin, IMPORT_CHECK, &file, None).await;
    assert_eq!(notes(&differ.body), []);
    let report = take_rows(&h, &admin, &rows("")).await;
    assert_eq!(counts(&report), [3, 2, 2, 0, 0]);
    assert_eq!(
        notes(&report),
        [("BUDI", "same_person_maybe"), ("Budi", "same_person_maybe")]
    );

    // In the file and in a recorded Family that has the NIK.
    let rows = [
        row(OTHER_CARD, "", "PAIMAN", HEAD, "01/01/1950"),
        row(OTHER_CARD, "", "SUTRISNO", CHILD, "12/03/1980"),
    ];
    let report = take_rows(&h, &admin, &rows).await;
    assert_eq!(counts(&report), [2, 1, 1, 0, 0]);
    assert_eq!(notes(&report), [("SUTRISNO", "same_person_maybe")]);
}

/// One head without a NIK is enough not to know.
#[sqlx::test]
async fn heads_of_whom_one_has_a_nik_may_be_one_person(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let head = |card, nik| row(card, nik, "SUTRISNO", HEAD, "12/03/1980");
    let report = take_rows(
        &h,
        &admin,
        &[head(NEW_CARD, SUTRISNO), head(OTHER_CARD, "")],
    )
    .await;
    assert_eq!(counts(&report), [2, 2, 0, 0, 2]);
    for (_, codes) in refused(&report) {
        assert_eq!(codes, ["family_twice"]);
    }
}

/// Without a number and a birth date, everyone's name has to agree.
#[sqlx::test]
async fn a_name_alone_does_not_tell_a_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let family = |child| [row("", "", "SITI", HEAD, ""), row("", "", child, CHILD, "")];
    let report = take_rows(&h, &admin, &family("ANI")).await;
    assert_eq!(counts(&report), [2, 1, 1, 0, 0]);
    let report = take_rows(&h, &admin, &family("Ani")).await;
    assert_eq!(counts(&report), [2, 1, 0, 1, 0]);
    let report = take_rows(&h, &admin, &family("JOKO")).await;
    assert_eq!(counts(&report), [2, 1, 0, 0, 1]);
    assert_eq!(refused(&report)[0].1[0], "head_recorded");
}

/// "Mawar" and "Dusun Mawar" can both be Hamlets, and then a file that says
/// either is asked which one it means.
#[sqlx::test]
async fn hamlets_that_differ_by_their_term_are_asked_about(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let other: Uuid = sqlx::query_scalar(
        "UPDATE region_units SET name = 'Dusun Mawar' WHERE name = 'Melati' RETURNING id",
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    // With RWs nobody has to be asked, and either spelling fits.
    let mut file = Workbook::new(&[
        ["1", NEW_CARD, "", "SITI", "P", HEAD, "01/02/1980"],
        ["1", OTHER_CARD, "", "ANI", "P", HEAD, "03/04/1981"],
    ]);
    file.set(1, "Dusun", "Dusun Mawar");
    let send = |choices: Value| {
        let (h, admin, file) = (&h, &admin, file.bytes());
        async move {
            import_file(h, admin, IMPORT_CHECK, &file, Some(&choices))
                .await
                .body
        }
    };
    let report = send(json!([])).await;
    assert_eq!(counts(&report), [2, 2, 2, 0, 0]);
    assert_eq!(notes(&report), []);

    h.drop_rws().await;
    let report = send(json!([])).await;
    assert_eq!(counts(&report), [2, 2, 0, 0, 2]);
    assert_eq!(
        report["words"],
        json!([
            {"list": "hamlet", "text": "Dusun Mawar", "people": 1, "suggested": null},
            {"list": "hamlet", "text": "MAWAR", "people": 1, "suggested": null},
        ])
    );
    let report = send(json!([{"list": "hamlet", "text": "Dusun Mawar", "value": other}])).await;
    assert_eq!(counts(&report), [2, 2, 1, 0, 1]);
}

/// Review Focus 5: the file has RW numbers, the Village has none.
#[sqlx::test]
async fn without_rws_the_hamlet_and_the_rt_lead_to_the_place(pool: PgPool) {
    let h = Harness::new(pool).await;
    let rt = h.rt(1, 3).await;
    h.drop_rws().await;
    let admin = h.admin().await;
    let reply = take(&h, &admin, json!([])).await;
    assert_ok(&reply);
    assert_eq!(counts(&reply.body), [34, 15, 10, 0, 5]);
    for head in ["SUTRISNO", "PONIMAN"] {
        assert_eq!(
            form_of(&h, &admin, head).await["rt_id"],
            json!(rt),
            "{head}"
        );
    }
    // Only the RW could contradict the Hamlet.
    assert!(
        notes(&reply.body)
            .iter()
            .all(|(_, code)| *code != "hamlet_differs")
    );
    assert_eq!(refused(&reply.body)[4], ("TARNO", vec!["two_places"]));
    assert_eq!(reply.body["refused"][2]["place"], "RT 009 RW 001 MAWAR");
}

#[sqlx::test]
async fn without_rws_an_unknown_hamlet_is_asked(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.drop_rws().await;
    let admin = h.admin().await;
    let hamlet: Uuid = sqlx::query_scalar(
        "UPDATE region_units SET name = 'Mawar Indah' WHERE name = 'Mawar' RETURNING id",
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    let melati: Uuid = sqlx::query_scalar(
        "UPDATE region_units SET name = 'Melatii' WHERE name = 'Melati' RETURNING id",
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    let report = check(&h, &admin, json!([])).await.body;
    assert_eq!(report["ready"], 0);
    // Every spelling of one Hamlet is one word.
    assert_eq!(
        report["words"].as_array().unwrap()[..2],
        [
            json!({"list": "hamlet", "text": "MAWAR", "people": 23, "suggested": null}),
            json!({"list": "hamlet", "text": "MELATI", "people": 11, "suggested": melati}),
        ]
    );
    assert_eq!(refused(&report)[0], ("SUTRISNO", vec!["hamlet_unknown"]));

    let choices = json!([
        {"list": "hamlet", "text": "MAWAR", "value": hamlet},
        {"list": "hamlet", "text": "MELATI", "value": melati},
    ]);
    let report = check(&h, &admin, choices.clone()).await.body;
    assert_eq!(counts(&report), [34, 15, 10, 0, 5]);
}

#[sqlx::test]
async fn an_rt_out_of_use_takes_no_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    sqlx::query("UPDATE region_units SET is_active = false WHERE id = $1")
        .bind(h.rt(1, 3).await)
        .execute(&h.pool)
        .await
        .unwrap();
    let report = take(&h, &admin, json!([])).await.body;
    assert_eq!(refused(&report)[0], ("SUTRISNO", vec!["rt_inactive"]));
    assert_eq!(report["refused"][0]["draft"]["rt_id"], Value::Null);
}

/// D-68, D-77: a number in a text would be shown and printed unmasked.
#[sqlx::test]
async fn a_text_that_no_form_would_take_stays_empty(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let long = "A".repeat(101);
    let row = |rt, card, name| [rt, card, "", name, "L", "Kepala Keluarga", "12/03/1980"];
    let mut file = Workbook::new(&[
        row("1", "9999990101200021", "SARJONO"),
        row("1", "9999990101200022", "NIK 9999 9912 0380 0001"),
        row("1", "9999990101200023", &long),
        row("1", "9999990101200024", " - "),
        row("1", "9999990101200025", "TUKIRAN"),
    ]);
    file.set(0, "Alamat", "JL. 9999991203800001");
    file.set(4, "Tempat Lahir", &long);
    let report = import_file(&h, &admin, IMPORT, &file.bytes(), None)
        .await
        .body;
    assert_eq!(counts(&report), [5, 5, 2, 0, 3], "{report}");
    assert_eq!(
        notes(&report),
        [("SARJONO", "number_in_text"), ("TUKIRAN", "text_too_long")]
    );
    let codes: Vec<_> = refused(&report)
        .into_iter()
        .map(|(_, codes)| codes)
        .collect();
    assert_eq!(
        codes,
        [["number_in_text"], ["text_too_long"], ["name_missing"]]
    );
    assert_eq!(form_of(&h, &admin, "SARJONO").await["address"], Value::Null);
}

#[sqlx::test]
async fn a_locked_baseline_takes_no_file(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    h.lock_baseline().await;
    for reply in [
        check(&h, &admin, json!([])).await,
        take(&h, &admin, json!([])).await,
    ] {
        assert_problem(&reply, StatusCode::CONFLICT, "population_locked");
    }
}

#[sqlx::test]
async fn an_error_on_the_way_leaves_nothing_behind(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for statement in [
        "CREATE FUNCTION fail() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'stopped by the test'; END $$",
        "CREATE TRIGGER fail BEFORE INSERT ON residents FOR EACH ROW
         WHEN (NEW.name = 'ANDIKA') EXECUTE FUNCTION fail()",
    ] {
        sqlx::query(statement).execute(&h.pool).await.unwrap();
    }
    let reply = take(&h, &admin, json!([])).await;
    assert_problem(&reply, StatusCode::INTERNAL_SERVER_ERROR, "internal_error");
    for table in ["families", "residents", "population_state", "imports"] {
        assert_eq!(count(&h.pool, table).await, 0, "{table}");
    }
}

/// The RTs that got a Family no longer are as they were checked (D-77).
#[sqlx::test]
async fn a_take_over_marks_the_rts_it_fills(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    h.save(&admin, &family(&h).await).await;
    let mut other = family(&h).await;
    other["rt_id"] = json!(h.rt(1, 2).await);
    other["card_number"] = Value::Null;
    other["members"] = json!([{"name": "Supardi", "sex": "male", "relationship": "head"}]);
    h.save(&admin, &other).await;
    for rt in [h.rt(1, 3).await, h.rt(1, 2).await] {
        let path = format!("/api/admin/population/rts/{rt}/check");
        let reply = h.put(&path, &admin, json!({"checked": true})).await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    }
    // Only case B is new at RT 3, and nothing at RT 2.
    let mut file = Workbook::new(&[[
        "3",
        "9999990101200002",
        "",
        "PONIMAN",
        "L",
        "Kepala Keluarga",
        "02/05/1975",
    ]]);
    file.set(0, "Alamat", "");
    let reply = import_file(&h, &admin, IMPORT, &file.bytes(), None).await;
    assert_eq!(counts(&reply.body), [1, 1, 1, 0, 0]);
    let changed: Vec<(Uuid, bool)> =
        sqlx::query_as("SELECT rt_id, changed_at IS NOT NULL FROM rt_checks")
            .fetch_all(&h.pool)
            .await
            .unwrap();
    assert_eq!(changed.len(), 2);
    for (rt, changed) in changed {
        assert_eq!(changed, rt == h.rt(1, 3).await);
    }
}

/// The app's own role takes the locks, not the owner of the tables.
#[sqlx::test]
async fn the_app_may_lock_the_families(pool: PgPool) {
    let mut tx = pool.begin().await.unwrap();
    for statement in [
        "SET LOCAL ROLE pranata_app",
        "LOCK TABLE families IN EXCLUSIVE MODE",
        "LOCK TABLE residents IN EXCLUSIVE MODE",
    ] {
        sqlx::query(statement).execute(&mut *tx).await.unwrap();
    }
}

/// Stop whoever records `name` until the answer is committed.
async fn stop_at(h: &Harness, name: &str) -> sqlx::Transaction<'static, sqlx::Postgres> {
    // The very first write holds back every other one by itself.
    begin_write(&mut h.pool.acquire().await.unwrap(), Mode::Demo)
        .await
        .unwrap();
    for statement in [
        "CREATE TABLE stop_at (name text)",
        "CREATE FUNCTION stop() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF EXISTS (SELECT 1 FROM stop_at WHERE name = NEW.name) THEN
                 PERFORM pg_advisory_xact_lock_shared(1);
             END IF;
             RETURN NEW;
         END $$",
        "CREATE TRIGGER stop BEFORE INSERT ON residents FOR EACH ROW EXECUTE FUNCTION stop()",
    ] {
        sqlx::query(statement).execute(&h.pool).await.unwrap();
    }
    sqlx::query("INSERT INTO stop_at VALUES ($1)")
        .bind(name)
        .execute(&h.pool)
        .await
        .unwrap();
    let mut gate = h.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(1)")
        .execute(&mut *gate)
        .await
        .unwrap();
    gate
}

/// A save of case A by hand is half done when the file arrives. Taken over
/// without waiting for it, A would be there twice.
#[sqlx::test]
async fn a_take_over_waits_for_a_running_save(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let gate = stop_at(&h, "Wagiyem").await;
    let input = family(&h).await;
    let (saved, taken, ()) = tokio::join!(
        h.post(FAMILIES, &admin, input),
        async {
            common::wait_for_lock_waits(&h.pool, 1).await;
            take(&h, &admin, json!([])).await
        },
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            gate.commit().await.unwrap();
        },
    );
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.body);
    assert_ok(&taken);
    assert_eq!(counts(&taken.body), [34, 15, 9, 1, 5]);
}

/// The save has locked its own Family when the take-over asks for the table,
/// and writes to it afterwards. With a weaker lock each would wait for the
/// other.
#[sqlx::test]
async fn a_take_over_and_a_change_do_not_deadlock(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let path = format!("{FAMILIES}/{}", saved["id"].as_str().unwrap());
    let mut form = h.form(&admin, &saved["id"]).await;
    add(&mut form, child("Budi"));

    // Holding the numbers' lock stops the change after it locked its Family.
    let mut gate = h.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(0x4e49_4b53_0000_0000_i64)
        .execute(&mut *gate)
        .await
        .unwrap();
    let (changed, taken, ()) = tokio::join!(
        h.put(&path, &admin, form),
        async {
            common::wait_for_lock_waits(&h.pool, 1).await;
            take(&h, &admin, json!([])).await
        },
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            gate.commit().await.unwrap();
        },
    );
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_ok(&taken);
    assert_eq!(counts(&taken.body), [34, 15, 9, 1, 5]);
}

/// The other way round: the file is half taken over when someone saves the
/// same card by hand.
#[sqlx::test]
async fn a_save_waits_for_a_running_take_over(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let gate = stop_at(&h, "ANDIKA").await;
    let input = family(&h).await;
    let (taken, refused, ()) = tokio::join!(
        take(&h, &admin, json!([])),
        async {
            common::wait_for_lock_waits(&h.pool, 1).await;
            h.post(FAMILIES, &admin, input).await
        },
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            gate.commit().await.unwrap();
        },
    );
    assert_ok(&taken);
    assert_eq!(counts(&taken.body), [34, 15, 10, 0, 5]);
    assert_problem(
        &refused,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(refused.body["errors"][0]["code"], "card_number_taken");
    assert_eq!(count(&h.pool, "families").await, 10);
}

#[sqlx::test]
async fn two_take_overs_at_once_record_nobody_twice(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let gate = stop_at(&h, "ANDIKA").await;
    let choices = json!([]);
    let (one, two, ()) = tokio::join!(
        take(&h, &admin, choices.clone()),
        take(&h, &admin, choices.clone()),
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            gate.commit().await.unwrap();
        },
    );
    let mut ready = [one, two].map(|reply| {
        assert_ok(&reply);
        reply.body["ready"].as_u64().unwrap()
    });
    ready.sort_unstable();
    assert_eq!(ready, [0, 10]);
    assert_eq!(count(&h.pool, "residents").await, 25);
}

/// An RT cannot be closed or ticked while Families are on their way into it.
/// The take-over holds it while it still waits for the tables.
#[sqlx::test]
async fn a_tick_and_a_closing_wait_for_a_running_take_over(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    begin_write(&mut h.pool.acquire().await.unwrap(), Mode::Demo)
        .await
        .unwrap();
    let mut save = h.pool.begin().await.unwrap();
    // What a save holds from its first lock on a Family.
    sqlx::query("LOCK TABLE families IN ROW SHARE MODE")
        .execute(&mut *save)
        .await
        .unwrap();
    let rt = h.rt(1, 3).await;
    let tick = format!("/api/admin/population/rts/{rt}/check");
    let close = format!("/api/admin/region/units/{rt}/deactivate");
    let (taken, ticked, closed, ()) = tokio::join!(
        take(&h, &admin, json!([])),
        async {
            common::wait_for_lock_waits(&h.pool, 1).await;
            h.put(&tick, &admin, json!({"checked": true})).await
        },
        async {
            common::wait_for_lock_waits(&h.pool, 1).await;
            h.call(Method::POST, &close, Some(&admin), Some(json!({})))
                .await
        },
        async {
            common::wait_for_lock_waits(&h.pool, 3).await;
            save.commit().await.unwrap();
        },
    );
    assert_ok(&taken);
    // With the first Families of an RT that had none.
    assert_eq!(ticked.status, StatusCode::NO_CONTENT, "{}", ticked.body);
    assert_problem(&closed, StatusCode::CONFLICT, "region_unit_has_families");
}

/// The keys of `OpenSID`'s sheet that are read.
const OPENSID_KEYS: [&str; 20] = [
    "nama",
    "no_kk",
    "nik",
    "status_dasar",
    "kk_level",
    "sex",
    "tempatlahir",
    "tanggallahir",
    "dusun",
    "rw",
    "rt",
    "alamat",
    "agama_id",
    "pendidikan_kk_id",
    "pekerjaan_id",
    "status_kawin",
    "warganegara_id",
    "nama_ayah",
    "nama_ibu",
    "ket",
];

/// A man who heads a Family at RT 003 RW 001, coded in numbers.
fn opensid_head() -> Vec<String> {
    [
        "SUGENG",
        "9999990101200041",
        "9999991402790201",
        "1",
        "1",
        "1",
        "PEKANBARU",
        "14-02-1979",
        "Mawar",
        "1",
        "3",
        "",
        "1",
        "5",
        "9",
        "2",
        "1",
        "",
        "",
        "",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn opensid_set(row: &mut [String], key: &str, text: &str) {
    let at = OPENSID_KEYS.iter().position(|one| *one == key).unwrap();
    text.clone_into(&mut row[at]);
}

fn opensid_sheet(rows: &[Vec<String>]) -> Vec<u8> {
    let rows: String = rows.iter().map(|row| row_of(row)).collect();
    population_harness::xlsx(&(row_of(&OPENSID_KEYS) + &rows))
}

async fn check_file(h: &Harness, session: &Session, file: &[u8], choices: Value) -> Reply {
    import_file(h, session, IMPORT_CHECK, file, Some(&choices)).await
}

/// The members of a recorded Family without their ids.
fn people(form: &Value) -> Value {
    let mut members = form["members"].clone();
    for member in members.as_array_mut().unwrap() {
        member.as_object_mut().unwrap().remove("id");
    }
    members
}

#[sqlx::test]
async fn opensids_sheet_is_read_by_its_keys_in_numbers_and_labels(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let file = fixture("opensid.xlsx");
    // Below the row of `###` stands a NIK as a number, which would refuse the
    // file were it read.
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_ok(&reply);
    assert_eq!(reply.body["layout"], "open_sid");
    assert_eq!(counts(&reply.body), [5, 2, 2, 0, 0], "{}", reply.body);
    assert_eq!(reply.body["words"], json!([]));
    assert_eq!(
        notes(&reply.body),
        [
            ("MBAH WIRYO", "not_living_here"),
            ("SUROTO", "not_living_here"),
        ]
    );

    let numbered = form_of(&h, &admin, "SUGENG").await;
    assert_eq!(numbered["rt_id"], json!(h.rt(1, 1).await));
    assert_eq!(numbered["card_number"], "9999990101200041");
    assert_eq!(numbered["address"], "JL. KENANGA 2");
    assert_eq!(
        people(&numbered),
        json!([
            {
                "nik": "9999991402790201", "name": "SUGENG", "sex": "male",
                "relationship": "head", "birth_date": "1979-02-14",
                "birth_place": "PEKANBARU", "citizenship": "wni", "religion": "islam",
                "education": "senior", "occupation": 9, "marital_status": "married",
                "reads": null, "father_name": "KARTO", "mother_name": "SARMI",
                "notes": "Ketua kelompok tani",
            },
            {
                "nik": "9999994306820202", "name": "MARYATI", "sex": "female",
                "relationship": "wife", "birth_date": "1982-06-03",
                "birth_place": "PEKANBARU", "citizenship": "wni", "religion": "islam",
                "education": "junior", "occupation": 2, "marital_status": "married",
                "reads": null, "father_name": null, "mother_name": null, "notes": null,
            },
            {
                "nik": "9999990910110203", "name": "DIMAS", "sex": "male",
                "relationship": "child", "birth_date": "2011-10-09",
                "birth_place": "PEKANBARU", "citizenship": "wni", "religion": "islam",
                "education": "primary_unfinished", "occupation": 3,
                "marital_status": "single", "reads": null, "father_name": "SUGENG",
                "mother_name": "MARYATI", "notes": null,
            },
        ])
    );
    let labelled = form_of(&h, &admin, "ROSIDA").await;
    assert_eq!(labelled["rt_id"], json!(h.rt(2, 1).await));
    assert_eq!(each(&labelled, "sex"), ["female", "male"]);
    assert_eq!(each(&labelled, "relationship"), ["head", "child"]);
    assert_eq!(each(&labelled, "birth_date"), ["1975-11-30", "2004-03-21"]);
    assert_eq!(each(&labelled, "education"), ["diploma_3", "senior"]);
    assert_eq!(each(&labelled, "occupation"), [99, 3]);
    assert_eq!(each(&labelled, "marital_status"), ["widowed", "single"]);
    assert_eq!(each(&labelled, "citizenship"), ["wni", "wni"]);

    // The same file again.
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file, None).await;
    assert_eq!(counts(&reply.body), [5, 2, 0, 2, 0], "{}", reply.body);
}

#[sqlx::test]
async fn a_code_that_opensids_list_does_not_have_is_asked_about(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut head = opensid_head();
    for (key, text) in [
        ("warganegara_id", "3"),
        ("agama_id", "8"),
        ("pekerjaan_id", "95"),
        // OpenSID writes zero for nothing.
        ("pendidikan_kk_id", "0"),
    ] {
        opensid_set(&mut head, key, text);
    }
    let mut child = opensid_head();
    for (key, text) in [
        ("nama", "DIMAS"),
        ("nik", ""),
        ("kk_level", "12"),
        ("sex", "3"),
        ("status_kawin", "5"),
    ] {
        opensid_set(&mut child, key, text);
    }
    let reply = check_file(&h, &admin, &opensid_sheet(&[head, child]), json!([])).await;
    assert_ok(&reply);
    let words: Vec<_> = reply.body["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|word| {
            (
                word["list"].as_str().unwrap(),
                word["text"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        words,
        [
            ("relationship", "12"),
            ("religion", "8"),
            ("occupation", "95"),
            ("marital_status", "5"),
            ("citizenship", "Dua Kewarganegaraan"),
        ]
    );
    assert_eq!(
        refused(&reply.body),
        [("SUGENG", vec!["sex_unknown", "relationship_unknown"])]
    );
}

#[sqlx::test]
async fn a_nik_that_opensids_sheet_holds_as_a_number_refuses_it(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let head = opensid_head();
    let nik = &head[2];
    let file = row_of(&OPENSID_KEYS)
        + &row_of(&head).replace(
            &[CELL.0, nik, CELL.1].concat(),
            &["<c><v>", nik, "</v></c>"].concat(),
        );
    let file = population_harness::xlsx(&file);
    let reply = check_file(&h, &admin, &file, json!([])).await;
    assert_file_error(&reply, "number_stored_as_number");
}

/// What the columns about officers and dates of change hold in `siak.xls`.
const OFFICERS: [&str; 4] = [
    "PETUGAS REGISTRASI",
    "operator-contoh",
    "17-08-2024",
    "02-05-2019",
];

#[sqlx::test]
async fn siaks_list_is_read_and_everyone_taken_as_wni(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let file = fixture("siak.xls");
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_ok(&reply);
    assert_eq!(reply.body["layout"], "siak");
    assert_eq!(counts(&reply.body), [4, 2, 2, 0, 0], "{}", reply.body);
    assert_eq!(reply.body["words"], json!([]));
    assert_eq!(
        reply.body["notes"],
        json!([
            {"row": 0, "name": null, "code": "citizenship_assumed"},
            {"row": 5, "name": "KASNO", "code": "not_living_here"},
        ])
    );
    let body = reply.body.to_string();
    for value in OFFICERS {
        assert!(!body.contains(value), "{value} is in the reply");
    }

    let form = form_of(&h, &admin, "BASUKI").await;
    assert_eq!(form["rt_id"], json!(h.rt(1, 3).await));
    assert_eq!(each(&form, "citizenship"), ["wni", "wni", "wni"]);
    assert_eq!(each(&form, "relationship"), ["head", "wife", "child"]);
    assert_eq!(
        each(&form, "birth_date"),
        ["1977-04-04", "1980-12-12", "2012-07-23"]
    );
    assert_eq!(form["members"][2]["father_name"], "BASUKI");
    assert_eq!(form["members"][2]["mother_name"], "SUPARTI");
    assert_eq!(form["members"][2]["education"], "primary_unfinished");
}

#[sqlx::test]
async fn without_rws_the_hamlet_is_said_for_each_rw_of_siaks_file(pool: PgPool) {
    let h = Harness::new(pool).await;
    let rts = [h.rt(1, 3).await, h.rt(1, 2).await];
    let hamlet: Uuid = sqlx::query_scalar("SELECT id FROM region_units WHERE name = 'Mawar'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    h.drop_rws().await;
    let admin = h.admin().await;
    let file = fixture("siak.xls");

    let report = check_file(&h, &admin, &file, json!([])).await.body;
    assert_eq!(counts(&report), [4, 2, 0, 0, 2], "{report}");
    assert_eq!(
        refused(&report),
        [
            ("BASUKI", vec!["hamlet_needed"]),
            ("JOKO SUSILO", vec!["hamlet_needed"]),
        ]
    );
    assert_eq!(
        report["words"],
        json!([{
            "list": "hamlet", "text": "RW 001", "people": 4, "suggested": null,
            "names_rw": true,
        }])
    );

    let choices = json!([{"list": "hamlet", "text": "RW 001", "value": hamlet}]);
    let report = check_file(&h, &admin, &file, choices.clone()).await.body;
    assert_eq!(counts(&report), [4, 2, 2, 0, 0], "{report}");
    assert_eq!(report["words"], json!([]));
    let reply = import_file(&h, &admin, IMPORT, &file, Some(&choices)).await;
    assert_ok(&reply);
    for (head, rt) in ["BASUKI", "JOKO SUSILO"].into_iter().zip(rts) {
        assert_eq!(
            form_of(&h, &admin, head).await["rt_id"],
            json!(rt),
            "{head}"
        );
    }
}

/// A word of an RW is for a file that names no Hamlet at all. One empty cell
/// in a file that does is not settled by it.
#[sqlx::test]
async fn an_empty_hamlet_among_named_ones_is_not_chosen_for(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet: Uuid = sqlx::query_scalar("SELECT id FROM region_units WHERE name = 'Mawar'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    h.drop_rws().await;
    let admin = h.admin().await;
    let mut file = Workbook::new(&[
        row(
            "9999990101200041",
            "",
            "SITI",
            "Kepala Keluarga",
            "1980-01-01",
        ),
        row(
            "9999990101200042",
            "",
            "AMINAH",
            "Kepala Keluarga",
            "1980-01-01",
        ),
    ]);
    file.set(1, "Dusun", "");
    let choices = json!([{"list": "hamlet", "text": "RW 001", "value": hamlet}]);
    let report = check_file(&h, &admin, &file.bytes(), choices).await.body;
    assert_eq!(refused(&report), [("AMINAH", vec!["hamlet_unknown"])]);
    assert_eq!(report["words"], json!([]));
}

/// No province's code starts with 0, so such a number stands for one that is
/// not known, as `OpenSID` makes up.
#[sqlx::test]
async fn a_number_that_starts_with_zero_is_not_a_number(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let card = "0199999999000001";
    let mut file = Workbook::new(&[
        row(
            card,
            "0199999999000002",
            "SITI",
            "Kepala Keluarga",
            "1980-01-01",
        ),
        row(card, "0199999999000002", "AMINAH", "Anak", "2010-01-01"),
        // No head, so the Family is refused and comes as a draft.
        row(
            "0199999999000003",
            "0199999999000004",
            "WATI",
            "Istri",
            "1985-01-01",
        ),
    ]);
    file.set(2, "Nama Kepala Keluarga", "WATI");
    let file = file.bytes();
    let reply = import_file(&h, &admin, IMPORT, &file, None).await;
    assert_ok(&reply);
    assert_eq!(counts(&reply.body), [3, 2, 1, 0, 1], "{}", reply.body);
    assert_eq!(
        notes(&reply.body),
        [
            ("SITI", "card_number_temporary"),
            ("SITI", "nik_temporary"),
            ("AMINAH", "nik_temporary"),
        ]
    );
    assert_eq!(
        refused(&reply.body),
        [(
            "WATI",
            vec!["head_missing", "card_number_temporary", "nik_temporary"]
        )]
    );
    let draft = &reply.body["refused"][0]["draft"];
    assert_eq!(draft["card_number"], Value::Null);
    assert_eq!(draft["members"][0]["nik"], Value::Null);
    let form = form_of(&h, &admin, "SITI").await;
    assert_eq!(form["card_number"], Value::Null);
    assert_eq!(each(&form, "nik"), [&Value::Null, &Value::Null]);

    // And it is recognised as a Family without numbers.
    let reply = import_file(&h, &admin, IMPORT_CHECK, &file, None).await;
    assert_eq!(counts(&reply.body), [3, 2, 0, 1, 1], "{}", reply.body);
}

/// `OpenSID` and SIAK do not name a row's head, so nothing says which rows
/// without a card number belong together.
#[sqlx::test]
async fn without_a_card_number_nobody_is_joined_where_no_head_is_named(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut head = opensid_head();
    opensid_set(&mut head, "no_kk", "");
    let mut child = head.clone();
    for (key, text) in [("nama", "DIMAS"), ("nik", ""), ("kk_level", "4")] {
        opensid_set(&mut child, key, text);
    }
    let siak = [
        "Nomor KK",
        "NIK",
        "Nama Penduduk",
        "Status",
        "Tempat Lahir",
        "Tanggal Lahir",
        "Kelamin",
        "Ayah",
        "Ibu",
        "Status Kawin",
        "SHDK",
        "Agama",
        "Alamat",
        "RW",
        "RT",
        "Pendidikan",
        "Pekerjaan",
    ];
    let person = |name, relationship| {
        row_of(&[
            "",
            "",
            name,
            "Hidup",
            "",
            "01-01-1980",
            "Laki-laki",
            "",
            "",
            "",
            relationship,
            "",
            "",
            "1",
            "3",
            "",
            "",
        ])
    };
    let siak = row_of(&siak) + &person("SUGENG", "Kepala Keluarga") + &person("DIMAS", "Anak");
    for file in [
        opensid_sheet(&[head, child]),
        population_harness::xlsx(&siak),
    ] {
        let report = check_file(&h, &admin, &file, json!([])).await.body;
        assert_eq!(counts(&report), [2, 2, 1, 0, 1], "{report}");
        assert_eq!(refused(&report), [("-", vec!["head_missing"])]);
    }
}

/// Prodeskel names the head, and its rows without a card number stay together,
/// also when that cell is empty.
#[sqlx::test]
async fn prodeskels_rows_without_a_card_number_stay_together_by_their_head(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut file = Workbook::new(&[
        row("", "", "SITI", "Kepala Keluarga", "1980-01-01"),
        row("", "", "AMINAH", "Anak", "2010-01-01"),
    ]);
    for named in [true, false] {
        if !named {
            file.set(0, "Nama Kepala Keluarga", "");
            file.set(1, "Nama Kepala Keluarga", "");
        }
        let report = check_file(&h, &admin, &file.bytes(), json!([])).await.body;
        assert_eq!(counts(&report), [2, 1, 1, 0, 0], "{report}");
    }
}

/// SIAK's list with these rows: the name, the card number, the relationship,
/// the birth date, the RW and the RT.
fn siak_sheet(rows: &[[&str; 6]]) -> Vec<u8> {
    let titles = [
        "Nomor KK",
        "NIK",
        "Nama Penduduk",
        "Status",
        "Tempat Lahir",
        "Tanggal Lahir",
        "Kelamin",
        "Ayah",
        "Ibu",
        "Status Kawin",
        "SHDK",
        "Agama",
        "Alamat",
        "RW",
        "RT",
        "Pendidikan",
        "Pekerjaan",
    ];
    let rows: String = rows
        .iter()
        .map(|&[name, card, relationship, born, rw, rt]| {
            row_of(&[
                card,
                "",
                name,
                "Hidup",
                "",
                born,
                "Laki-laki",
                "",
                "",
                "",
                relationship,
                "",
                "",
                rw,
                rt,
                "",
                "",
            ])
        })
        .collect();
    population_harness::xlsx(&(row_of(&titles) + &rows))
}

/// A Village without RWs, and the ids of its two Hamlets.
async fn without_rws(h: &Harness) -> [Uuid; 2] {
    let mut hamlets = [Uuid::nil(); 2];
    for (hamlet, name) in hamlets.iter_mut().zip(["Mawar", "Melati"]) {
        *hamlet = sqlx::query_scalar("SELECT id FROM region_units WHERE name = $1")
            .bind(name)
            .fetch_one(&h.pool)
            .await
            .unwrap();
    }
    h.drop_rws().await;
    hamlets
}

fn hamlet_of(text: &str, hamlet: Uuid) -> Value {
    json!({"list": "hamlet", "text": text, "value": hamlet})
}

#[sqlx::test]
async fn each_rw_of_a_file_without_hamlets_has_its_own(pool: PgPool) {
    let h = Harness::new(pool).await;
    let [mawar, melati] = without_rws(&h).await;
    let admin = h.admin().await;
    let file = siak_sheet(&[
        ["SITI", "", HEAD, "01-01-1980", "1", "1"],
        ["AMINAH", "", HEAD, "02-01-1980", "2", "1"],
        ["WATI", "", HEAD, "03-01-1980", "", "1"],
        ["SARI", NEW_CARD, HEAD, "04-01-1980", "1", "1"],
        ["DEWI", NEW_CARD, "Anak", "05-01-2010", "2", "1"],
    ]);
    let report = check_file(&h, &admin, &file, json!([])).await.body;
    let words: Vec<_> = report["words"]
        .as_array()
        .unwrap()
        .iter()
        .map(|word| {
            (
                word["text"].as_str().unwrap(),
                word["people"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(words, [("RW 001", 2), ("RW 002", 2), ("Tanpa RW", 1)]);

    // One Hamlet for two RWs does not make one place of them.
    let choices = json!([
        hamlet_of("RW 001", mawar),
        hamlet_of("RW 002", mawar),
        hamlet_of("Tanpa RW", mawar),
    ]);
    let report = check_file(&h, &admin, &file, choices).await.body;
    assert_eq!(refused(&report), [("SARI", vec!["two_places"])]);
    assert_eq!(
        report["refused"][0]["place"],
        "RT 001 RW 001 / RT 001 RW 002"
    );

    let choices = json!([
        hamlet_of("RW 001", mawar),
        hamlet_of("RW 002", melati),
        hamlet_of("Tanpa RW", mawar),
    ]);
    let reply = import_file(&h, &admin, IMPORT, &file, Some(&choices)).await;
    assert_ok(&reply);
    assert_eq!(counts(&reply.body), [5, 4, 3, 0, 1], "{}", reply.body);
    let at = |name: &'static str| {
        let (h, admin) = (&h, &admin);
        async move { form_of(h, admin, name).await["rt_id"].clone() }
    };
    assert_eq!(at("SITI").await, at("WATI").await);
    assert_ne!(at("SITI").await, at("AMINAH").await);
}

/// Nothing but the head tells a Family without numbers, and a choice made
/// differently puts it in another RT.
#[sqlx::test]
async fn a_hamlet_chosen_anew_records_no_family_twice(pool: PgPool) {
    let h = Harness::new(pool).await;
    let [mawar, melati] = without_rws(&h).await;
    let admin = h.admin().await;
    let file = |born| siak_sheet(&[["SITI", "", HEAD, born, "1", "1"]]);
    let first = json!([hamlet_of("RW 001", mawar)]);
    let reply = import_file(&h, &admin, IMPORT, &file("01-01-1980"), Some(&first)).await;
    assert_ok(&reply);
    let anew = json!([hamlet_of("RW 001", melati)]);
    for born in ["01-01-1980", ""] {
        let report = check_file(&h, &admin, &file(born), anew.clone()).await.body;
        assert_eq!(counts(&report)[..4], [1, 1, 0, 0], "{born}: {report}");
        assert_eq!(refused(&report)[0].1[0], "head_recorded", "{born}");
    }
    // Another birth date is another person.
    let report = check_file(&h, &admin, &file("01-01-1990"), anew).await.body;
    assert_eq!(counts(&report), [1, 1, 1, 0, 0], "{report}");
}

#[sqlx::test]
async fn people_on_a_second_sheet_are_not_dropped(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let head = opensid_head();
    let data = row_of(&OPENSID_KEYS) + &row_of(&head);
    // The template's sheet of codes has keys of the data sheet as its titles.
    let codes = row_of(&["kk_level", "sex"]) + &row_of(&["1", "1"]);
    let empty = row_of(&OPENSID_KEYS);
    let nik = &head[2];
    let numbered = data.replace(
        &[CELL.0, nik, CELL.1].concat(),
        &["<c><v>", nik, "</v></c>"].concat(),
    );
    for second in [&data, &numbered] {
        let file = population_harness::xlsx_sheets(&[("Data Penduduk", &data), ("Dua", second)]);
        let reply = check_file(&h, &admin, &file, json!([])).await;
        assert_file_error(&reply, "several_sheets");
    }
    for sheets in [
        [("Data Penduduk", &data), ("Kode Data", &codes)],
        [("Kode Data", &codes), ("Data Penduduk", &data)],
        [("Data Penduduk", &data), ("Kosong", &empty)],
    ] {
        let sheets = sheets.map(|(name, rows)| (name, rows.as_str()));
        let file = population_harness::xlsx_sheets(&sheets);
        let reply = check_file(&h, &admin, &file, json!([])).await;
        assert_ok(&reply);
        assert_eq!(counts(&reply.body), [1, 1, 1, 0, 0], "{}", reply.body);
    }
}

/// A card number without a digit, such as "BELUM ADA", says nothing and joins
/// nobody.
#[sqlx::test]
async fn a_card_number_without_a_digit_is_none(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let file = workbook(&[
        row("BELUM ADA", "", "SITI", HEAD, "1980-01-01"),
        row("BELUM ADA", "", "AMINAH", HEAD, "1981-01-01"),
    ]);
    let report = check_file(&h, &admin, &file, json!([])).await.body;
    assert_eq!(counts(&report), [2, 2, 2, 0, 0], "{report}");
    assert_eq!(notes(&report), []);
}
