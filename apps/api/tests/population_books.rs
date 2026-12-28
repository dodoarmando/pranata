//! The books B.2 and B.3 of a month, the Resident Register (B.1) and who signs
//! them (D-62, D-81, D-82, D-86, D-88).

mod common;
mod population_harness;

use axum::http::{StatusCode, header};
use common::{assert_golden, pdf_text};
use population_harness::{
    CARD, Harness, Reply, SUTRISNO, Session, WAGIYEM, assert_problem, invented_village,
    locked::{Village, corrected, founding, into_family, moving, person},
    prints, text_of,
};
use pranata::{
    access::Permission,
    population::recap::stored::{Way, content},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, macros::datetime};
use uuid::Uuid;

const MONTHS: &str = "/api/admin/population/months";
const SIGNERS: &str = "/api/admin/population/signers";

async fn print(v: &Village, month: &str, book: &str, body: Value) -> Reply {
    v.h.post(&format!("{MONTHS}/{month}/{book}/print"), &v.admin, body)
        .await
}

async fn month(v: &Village, month: &str) -> Value {
    let reply = v.h.get(&format!("{MONTHS}/{month}"), &v.admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

/// How many people of all four kinds.
fn people(four: &Value) -> usize {
    let columns = four.as_object().unwrap().values();
    let sum: i64 = columns.map(|count| count.as_i64().unwrap()).sum();
    sum.try_into().unwrap()
}

/// An Official in a Position, which is made unless it is the village head's.
/// Answers with the Tenure.
async fn tenure(h: &Harness, position: &str, name: &str, kind: &str) -> Uuid {
    sqlx::query(
        "INSERT INTO positions (kind, name, position) SELECT 'other', $1, 5
         WHERE NOT EXISTS (SELECT 1 FROM positions WHERE name = $1)",
    )
    .bind(position)
    .execute(&h.pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "WITH official AS (INSERT INTO officials (name) VALUES ($2) RETURNING id)
         INSERT INTO tenures (position_id, official_id, kind, starts_on)
         SELECT p.id, official.id, $3, '2026-01-01' FROM positions p, official WHERE p.name = $1
         RETURNING id",
    )
    .bind(position)
    .bind(name)
    .bind(kind)
    .fetch_one(&h.pool)
    .await
    .unwrap()
}

/// Two people from Siak, one of them a foreigner, found a Family in Mawar.
async fn couple_from_siak(v: &Village, on: &str) -> Value {
    let mut form = v.arrival(2, on).await;
    form["from"] = "Siak".into();
    let mut hana = person("Hana Lee", "wife");
    hana["citizenship"] = "wna".into();
    hana["birth_place"] = "Busan".into();
    let mut joko = person("Joko Susilo", "head");
    joko["sex"] = "male".into();
    form["family"]["new"]["members"] = json!([joko, hana]);
    form
}

/// December 2026 in a small Village, with every kind of change. November is
/// stored and counted Sari's birth and Kartini's death, which are voided in
/// December. It is 15 December.
async fn december(pool: PgPool) -> Village {
    let mut v = Village::new(pool).await;
    invented_village(&v.h).await;
    let sari = v.record("births", &v.birth("2026-11-05").await).await;
    let kartini = v
        .record("deaths", &v.death(&v.alone, 0, "2026-11-15").await)
        .await;
    v.later(datetime!(2026-12-15 03:00 UTC)).await;
    v.store_month().await;

    v.voided(&sari).await;
    v.voided(&kartini).await;
    // One that happened in November, and one that never did.
    let mut late = v.birth("2026-11-28").await;
    late["child"]["name"] = "Bayu".into();
    late["child"]["sex"] = "male".into();
    let bayu = v.record("births", &late).await;
    let mut wrong = v.birth("2026-12-01").await;
    wrong["child"]["name"] = "Salah Ketik".into();
    let wrong = v.record("births", &wrong).await;
    v.voided(&wrong).await;
    let mut citra = v.birth("2026-12-02").await;
    citra["child"]["name"] = "Citra".into();
    citra["child"]["birth_place"] = "Desa Contoh".into();
    v.record("births", &citra).await;

    let siak = v
        .record("arrivals", &couple_from_siak(&v, "2026-12-03").await)
        .await;
    let mut tini = v.arrival(1, "2026-12-04").await;
    tini["header"]["record_correction"] = true.into();
    let tini = v.record("arrivals", &tini).await;
    let budi = &v.couple["members"][2]["id"];
    let melati = v.h.rt(2, 1).await;
    let split = founding(
        &v,
        &[&v.couple["id"]],
        &[(budi, "head")],
        melati,
        "2026-12-06",
    )
    .await;
    v.record("regroups", &split).await;
    let tini = &tini["families"][0]["family"]["id"];
    v.record("moves", &moving(&v, &[tini], melati, "2026-12-08").await)
        .await;
    v.record("deaths", &v.death(&v.couple, 1, "2026-12-10").await)
        .await;
    // Bayu goes to live with Kartini, a join of Families in two Hamlets.
    let (from, to) = (&v.couple["id"], &v.alone["id"]);
    let bayu = &bayu["people"][0]["id"];
    let join = into_family(&v, to, &[from], &[(bayu, "relative")], "2026-12-11").await;
    v.record("regroups", &join).await;
    let siak = &siak["families"][0]["family"];
    v.record("departures", &v.departure(siak, "2026-12-12").await)
        .await;
    corrected(&v, &v.couple["id"], |form| {
        form["members"][0]["citizenship"] = "wna".into();
    })
    .await;
    // Budi, who heads his own Family by now.
    let budi = &split["target"]["new"]["id"];
    corrected(&v, budi, |form| form["members"][0]["sex"] = "female".into()).await;
    v
}

/// Whoever is asked to sign, in every golden text.
async fn office(h: &Harness) {
    tenure(h, "Kepala Desa", "Sri Contohwati", "definitive").await;
    tenure(h, "Sekretaris Desa", "Bagus Teladan", "definitive").await;
}

#[sqlx::test]
async fn the_recap_reads_like_the_form(pool: PgPool) {
    let v = december(pool).await;
    office(&v.h).await;
    let reply = print(&v, "2026-12", "recap", json!({})).await;
    let text = text_of(&reply);
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"rekapitulasi-penduduk-2026-12.pdf\""
    );
    for expected in [
        "Buku Rekapitulasi Jumlah Penduduk",
        "Bulan Desember 2026",
        "Jumlah penduduk awal bulan",
        "Tambahan bulan ini",
        "Pengurangan bulan ini",
        "Jml penduduk akhir bulan",
        "(7+8)",
        "(30+31)",
        "Mawar",
        "Melati",
        "Jumlah",
        "Contoh, 15 Desember 2026",
        "Mengetahui,",
        "Kepala Desa",
        "Sri Contohwati",
        "Sekretaris Desa",
        "Bagus Teladan",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    // It names no Resident.
    for name in ["Sari", "Kartini", "Budi", "Tini", "Joko"] {
        assert!(!text.contains(name), "{name} is there: {text}");
    }
    assert_golden("recap", &reply.bytes);
}

#[sqlx::test]
async fn the_mutation_register_reads_like_the_form(pool: PgPool) {
    let v = december(pool).await;
    office(&v.h).await;
    let reply = print(&v, "2026-12", "mutations", json!({})).await;
    let text = text_of(&reply);
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"mutasi-penduduk-2026-12.pdf\""
    );
    for expected in [
        "Buku Mutasi Penduduk Desa",
        "Bulan Desember 2026",
        "Tempat & tanggal lahir",
        "Penambahan",
        "Pengurangan",
        "Datang dari",
        "Pindah ke",
        "Lahir",
        "Siak",
        "Pekanbaru",
        "RSUD",
        "Baru dicatat",
        "Koreksi pencatatan",
        "Pembatalan kelahiran tanggal 05-11-2026",
        "Pembatalan kematian tanggal 15-11-2026",
        "Sri Contohwati",
        "Bagus Teladan",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    // Neither someone who only changed Hamlet nor a birth that never was.
    for absent in ["Budi", "Sutrisno", "Salah Ketik"] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }
    assert_golden("mutations", &reply.bytes);
}

/// Not every region calls them the same, and an office can be empty.
#[sqlx::test]
async fn an_empty_office_signs_under_the_titles_of_the_village(pool: PgPool) {
    let v = Village::new(pool).await;
    v.run("UPDATE positions SET name = 'Wali Nagari' WHERE kind = 'village_head'")
        .await;
    // The second of two is not asked, nor one that is no longer used.
    v.run(
        "INSERT INTO positions (kind, name, position, is_active)
         VALUES ('other', 'Sekretaris Lama', 4, false), ('other', 'Sekretaris Nagari', 5, true),
                ('other', 'Sekretaris Dua', 6, true)",
    )
    .await;
    let text = text_of(&print(&v, "2026-11", "recap", json!({})).await);
    for expected in ["Wali Nagari", "Sekretaris Nagari"] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    for absent in ["Sekretaris Desa", "Sekretaris Lama", "Sekretaris Dua"] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }
}

/// The lines of B.2 with `name`, as they are printed.
fn lines<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    text.lines().filter(|line| line.contains(name)).collect()
}

/// Both books of a month tell the same. B.2 leaves out who only changed Hamlet
/// and who was corrected, which the notes of B.3 name.
#[sqlx::test]
async fn the_register_adds_up_to_the_recap(pool: PgPool) {
    let v = december(pool).await;
    let total = month(&v, "2026-12").await["total"].clone();
    let text = text_of(&print(&v, "2026-12", "mutations", json!({})).await);
    // The text of a print does not tell which cells are empty.
    let months = v.months().await;
    let mut conn = v.h.pool.acquire().await.unwrap();
    let content = content(&mut conn, months.last().unwrap()).await.unwrap();
    let who = |way: Way| -> Vec<&str> {
        let lines = content.mutations.iter().filter(|line| line.way == way);
        lines.map(|line| line.name.as_str()).collect()
    };
    assert_eq!(who(Way::Born), ["Bayu", "Citra"]);
    assert_eq!(
        who(Way::Arrived),
        ["Kartini", "Joko Susilo", "Hana Lee", "Tini"]
    );
    assert_eq!(who(Way::Died), ["Wagiyem"]);
    assert_eq!(who(Way::Left), ["Sari", "Joko Susilo", "Hana Lee"]);

    // Born: Bayu and Citra.
    assert_eq!(people(&total["born"]), 2);
    for name in ["Bayu", "Citra"] {
        assert_eq!(lines(&text, name).len(), 1, "{text}");
        assert!(lines(&text, name)[0].contains("Lahir"), "{text}");
    }
    // Arrived: two from Siak, Tini and Kartini, whose death was voided. Not in
    // the register: three who moved to Melati and two corrected.
    assert_eq!(people(&total["arrived"]), 4 + 3 + 2);
    assert_eq!(text.matches("Siak").count(), 2);
    assert_eq!(lines(&text, "Tini").len(), 1);
    assert_eq!(lines(&text, "Kartini").len(), 1);
    assert_eq!(people(&total["died"]), 1);
    assert_eq!(text.matches("RSUD").count(), 1);
    // Left: two to Pekanbaru and Sari, who was never born.
    assert_eq!(people(&total["left"]), 3 + 3 + 2);
    assert_eq!(text.matches("Pekanbaru").count(), 2);
    assert_eq!(lines(&text, "Sari").len(), 1);

    let notes: Vec<Value> = month(&v, "2026-12").await["rows"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|row| row["notes"].as_array().unwrap().clone())
        .collect();
    for told in [
        "3 orang pindah ke Dusun Melati",
        "3 orang pindah dari Dusun Mawar",
        "Pembetulan kewarganegaraan 1 orang",
        "Pembetulan jenis kelamin 1 orang",
    ] {
        assert!(notes.contains(&told.into()), "{told}: {notes:?}");
    }

    // The numbers follow the changes: the two voids came first.
    let place = |name: &str| text.find(name).unwrap();
    for (before, after) in [
        ("Sari", "Kartini"),
        ("Kartini", "Bayu"),
        ("Bayu", "Citra"),
        ("Citra", "Joko"),
        ("Joko", "Hana"),
        ("Hana", "Tini"),
        ("Tini", "Wagiyem"),
    ] {
        assert!(place(before) < place(after), "{before}, {after}: {text}");
    }
}

/// An empty table could be one that was not filled in.
#[sqlx::test]
async fn a_register_without_a_line_says_so(pool: PgPool) {
    let v = Village::new(pool).await;
    let read = async |book: &str| text_of(&print(&v, "2026-11", book, json!({})).await);
    assert_eq!(read("mutations").await.matches("Nihil").count(), 1);
    // The recap always has its Hamlets.
    assert_eq!(read("recap").await.matches("Nihil").count(), 0);
    v.record("births", &v.birth("2026-11-05").await).await;
    assert_eq!(read("mutations").await.matches("Nihil").count(), 0);
}

/// November was not closed until January, so a void of that day counts in
/// December. Its line explains the date.
#[sqlx::test]
async fn a_void_tells_when_it_was_made(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let sari = v.record("births", &v.birth("2026-11-05").await).await;
    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    v.store_month().await;
    v.voided(&sari).await;
    let text = text_of(&print(&v, "2026-12", "mutations", json!({})).await);
    let line = lines(&text, "Sari").join(" ");
    let note = "Pembatalan kelahiran tanggal 05-11-2026, dibatalkan tanggal 05-01-2027";
    assert!(line.contains(&format!("- 05-01-2027 {note}")), "{text}");
}

/// Who was counted under another sex or citizenship leaves under it, as in B.3.
#[sqlx::test]
async fn the_register_tells_how_someone_was_counted(pool: PgPool) {
    let v = Village::new(pool).await;
    corrected(&v, &v.alone["id"], |form| {
        form["members"][0]["citizenship"] = "wna".into();
    })
    .await;
    v.record("departures", &v.departure(&v.alone, "2026-11-20").await)
        .await;
    let total = month(&v, "2026-11").await["total"].clone();
    assert_eq!(total["left"]["wni_p"], 1);
    assert_eq!(total["left"]["wna_p"], 0);
    let text = text_of(&print(&v, "2026-11", "mutations", json!({})).await);
    let line = lines(&text, "Kartini").join(" ");
    assert!(line.contains("WNI") && !line.contains("WNA"), "{text}");
}

/// The numbers of the columns stand on every page as the form has them.
fn numbered(columns: usize) -> String {
    let numbers: Vec<String> = (1..=columns).map(|number| number.to_string()).collect();
    numbers.join(" ")
}

#[sqlx::test]
async fn every_page_has_the_numbers_and_says_that_it_is_a_draft(pool: PgPool) {
    let v = Village::new(pool).await;
    for arrival in 0..3 {
        let mut form = v.arrival(1, "2026-11-10").await;
        let members: Vec<Value> = (0..40)
            .map(|n| {
                let relationship = if n == 0 { "head" } else { "relative" };
                person(&format!("Warga {arrival}{n:02}"), relationship)
            })
            .collect();
        form["family"]["new"]["members"] = members.into();
        v.record("arrivals", &form).await;
    }
    for (book, columns) in [("mutations", 13), ("recap", 33)] {
        for paper in ["f4", "a4"] {
            let reply = print(&v, "2026-11", book, json!({"paper": paper})).await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
            let pages = pdf_text(&reply.bytes);
            assert_eq!(pages.len() > 1, book == "mutations", "{}", pages.len());
            for page in &pages {
                let words: Vec<&str> = page.split_whitespace().collect();
                assert!(words.join(" ").contains(&numbered(columns)), "{page}");
                // In the header and across the page.
                assert_eq!(page.matches("KONSEP").count(), 2, "{page}");
            }
            if book == "mutations" {
                let text = pages.join("\n");
                for arrival in 0..3 {
                    for n in 0..40 {
                        let name = format!("Warga {arrival}{n:02}");
                        assert_eq!(text.matches(&name).count(), 1, "{name}");
                    }
                }
                assert_eq!(text.matches("Mengetahui").count(), 1);
            }
        }
    }
}

#[sqlx::test]
async fn each_print_leaves_an_entry(pool: PgPool) {
    let v = Village::new(pool).await;
    // One person in two lines is named once.
    let sari = v.record("births", &v.birth("2026-11-05").await).await;
    let mut gone = v.departure(&v.couple, "2026-11-20").await;
    let id = sari["people"][0]["id"].clone();
    gone["residents"] = json!([id]);
    v.record("departures", &gone).await;
    for book in ["recap", "mutations"] {
        assert_eq!(
            print(&v, "2026-11", book, json!({})).await.status,
            StatusCode::OK
        );
    }
    let changes = json!([
        {"field": "month", "before": null, "after": "2026-11-01"},
        {"field": "full_numbers", "before": null, "after": false},
    ]);
    let entry = |id: &str, summary: &str, residents: Vec<Uuid>| {
        (
            id.to_owned(),
            summary.to_owned(),
            changes.clone(),
            residents,
        )
    };
    // The recap only counts, so nobody is in it.
    assert_eq!(
        prints(&v.h).await,
        [
            entry("monthly_recap", "Printed a Monthly Recap", vec![]),
            entry(
                "mutation_register",
                "Printed a Mutation Register",
                vec![id.as_str().unwrap().parse().unwrap()]
            ),
        ]
    );
    // It is told in the history of everyone in it.
    let path = format!(
        "/api/admin/population/residents/{}/print",
        id.as_str().unwrap()
    );
    let text = text_of(&v.h.post(&path, &v.admin, json!({})).await);
    assert!(text.contains("Dicetak: Buku mutasi penduduk"), "{text}");
}

#[sqlx::test]
async fn a_print_of_no_month_is_refused(pool: PgPool) {
    let v = Village::new(pool).await;
    for book in ["recap", "mutations"] {
        for absent in ["2026-10", "2026-12", "2026-11-01"] {
            let reply = print(&v, absent, book, json!({})).await;
            assert_problem(&reply, StatusCode::NOT_FOUND, "month_not_found");
        }
        let reply = print(&v, "2026-11", book, json!({"paper": "letter"})).await;
        assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");
    }
    assert_eq!(prints(&v.h).await, []);
}

async fn signers(v: &Village) -> Value {
    let reader = v.h.session(&[Permission::ResidentRead]).await;
    let reply = v.h.get(SIGNERS, &reader).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

#[sqlx::test]
async fn the_office_signs_unless_someone_else_is_chosen(pool: PgPool) {
    let v = Village::new(pool).await;
    invented_village(&v.h).await;
    // Nobody holds either Position: a line to sign on.
    assert_eq!(
        signers(&v).await,
        json!({"village_head": null, "secretary": null, "others": []})
    );
    let read = async |body: Value| text_of(&print(&v, "2026-11", "recap", body).await);
    let text = read(json!({})).await;
    assert!(text.contains("Kepala Desa"), "{text}");
    assert!(text.contains("Sekretaris Desa"), "{text}");

    let head = tenure(&v.h, "Kepala Desa", "Sri Contohwati", "appointee").await;
    let secretary = tenure(&v.h, "Sekretaris Desa", "Bagus Teladan", "acting").await;
    let clerk = tenure(&v.h, "Kaur Umum", "Ayu Misal", "definitive").await;
    let choice = |tenure: Uuid, name: &str, title: &str, kind: &str| json!({"tenure": tenure, "name": name, "title": title, "kind": kind});
    assert_eq!(
        signers(&v).await,
        json!({
            "village_head": choice(head, "Sri Contohwati", "Kepala Desa", "appointee"),
            "secretary": choice(secretary, "Bagus Teladan", "Sekretaris Desa", "acting"),
            "others": [choice(clerk, "Ayu Misal", "Kaur Umum", "definitive")],
        })
    );
    let text = read(json!({})).await;
    for expected in [
        "Pj. Kepala Desa",
        "Sri Contohwati",
        "Plt. Sekretaris Desa",
        "Bagus Teladan",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }

    let text = read(json!({"secretary": clerk})).await;
    for expected in ["Sri Contohwati", "Kaur Umum", "Ayu Misal"] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    for absent in ["Bagus Teladan", "Sekretaris"] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }

    sqlx::query("UPDATE tenures SET ends_on = '2026-11-20' WHERE id = ANY($1)")
        .bind([head, clerk])
        .execute(&v.h.pool)
        .await
        .unwrap();
    let before = prints(&v.h).await.len();
    for body in [
        json!({"secretary": clerk}),
        json!({"village_head": head}),
        json!({"village_head": Uuid::nil()}),
    ] {
        let reply = print(&v, "2026-11", "mutations", body).await;
        assert_problem(&reply, StatusCode::UNPROCESSABLE_ENTITY, "signer_inactive");
    }
    assert_eq!(prints(&v.h).await.len(), before);
    assert_eq!(signers(&v).await["village_head"], Value::Null);
    let text = read(json!({})).await;
    assert!(!text.contains("Sri Contohwati"), "{text}");
    assert!(text.contains("Bagus Teladan"), "{text}");
}

const REGISTER: &str = "/api/admin/population/register/print";

/// Ask for the Resident Register of `scope`.
async fn register(h: &Harness, session: &Session, scope: Value) -> Reply {
    h.post(REGISTER, session, json!({"scope": scope})).await
}

fn rt_scope(id: Uuid) -> Value {
    json!({"kind": "rt", "id": id})
}

async fn hamlet(h: &Harness, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM region_units WHERE level = 'hamlet' AND name = $1")
        .bind(name)
        .fetch_one(&h.pool)
        .await
        .unwrap()
}

/// Four Families, saved in another order than the register has them, before any
/// lock. Between them they use most codes of the form.
async fn neighbours(h: &Harness, admin: &Session) {
    let save = async |rw: i16, rt: i16, card: Value, address: Value, members: Value| {
        let family = json!({
            "id": Uuid::new_v4(), "rt_id": h.rt(rw, rt).await,
            "card_number": card, "address": address, "members": members,
        });
        h.save(admin, &family).await;
    };
    save(
        2,
        1,
        Value::Null,
        Value::Null,
        json!([{
            "name": "Hana Lee", "sex": "female", "relationship": "head",
            "citizenship": "wna", "marital_status": "divorced", "reads": "a",
            "birth_place": "Busan", "birth_date": "1975-02-01",
        }]),
    )
    .await;
    // No address: after the Family at house 7 of the same RT.
    save(
        1,
        3,
        Value::Null,
        Value::Null,
        json!([{"name": "Darto", "sex": "male", "relationship": "head",
                "marital_status": "widowed"}]),
    )
    .await;
    // The head is not the first on the card.
    save(
        1,
        3,
        CARD.into(),
        "Jl. Melati 7".into(),
        json!([
            {
                "nik": WAGIYEM, "name": "Wagiyem", "sex": "female", "relationship": "wife",
                "birth_place": "Desa Contoh", "birth_date": "1983-07-15",
                "citizenship": "wni", "religion": "islam", "education": "senior",
                "occupation": 2, "marital_status": "married", "reads": "al",
            },
            {
                "nik": SUTRISNO, "name": "Sutrisno", "sex": "male", "relationship": "head",
                "birth_place": "Desa Contoh", "birth_date": "1980-03-12",
                "citizenship": "wni", "religion": "islam", "education": "bachelor",
                "occupation": 9, "marital_status": "married", "reads": "ald",
                "notes": "Ketua RT",
            },
            {"name": "Budi", "sex": "male", "relationship": "child",
             "marital_status": "single", "reads": "l"},
            {"name": "Tini", "sex": "female", "relationship": "helper",
             "marital_status": "ended", "reads": "d"},
            {"name": "Mbah Karso", "sex": "male", "relationship": "parent",
             "marital_status": "ended", "reads": "ad"},
        ]),
    )
    .await;
    save(
        1,
        1,
        Value::Null,
        "Jl. Kenanga 2".into(),
        json!([{"name": "Joko Susilo", "sex": "male", "relationship": "head"}]),
    )
    .await;
}

/// The names in the order of the register of [`neighbours`].
const NEIGHBOURS: [&str; 8] = [
    "Joko Susilo",
    "Sutrisno",
    "Wagiyem",
    "Budi",
    "Tini",
    "Mbah Karso",
    "Darto",
    "Hana Lee",
];

/// The names stand in `text` in this order.
#[track_caller]
fn assert_in_order(text: &str, names: &[&str]) {
    let mut after = 0;
    for name in names {
        let at = text[after..].find(name);
        after += at.unwrap_or_else(|| panic!("{name} is not in its place: {text}"));
    }
}

#[sqlx::test]
async fn the_resident_register_reads_like_the_form(pool: PgPool) {
    let h = Harness::new(pool).await;
    invented_village(&h).await;
    let admin = h.admin().await;
    office(&h).await;
    neighbours(&h, &admin).await;

    let reply = register(&h, &admin, json!({"kind": "village"})).await;
    let text = text_of(&reply);
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"buku-induk-penduduk.pdf\""
    );
    for expected in [
        "Buku Induk Penduduk",
        "Seluruh desa, per 25 November 2026",
        "Desa Contoh, Kecamatan Contoh Hilir, Kabupaten Contoh",
        "Tempat & tanggal lahir",
        "Tempat lahir",
        SUTRISNO,
        WAGIYEM,
        CARD,
        "Ketua RT",
        "Contoh, 25 November 2026",
        "Mengetahui,",
        "Sri Contohwati",
        "Bagus Teladan",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    assert!(!text.contains("KONSEP"), "{text}");
    assert_in_order(&text, &NEIGHBOURS);
    assert_golden("register", &reply.bytes);
}

#[sqlx::test]
async fn the_resident_register_is_signed_on_the_paper_asked_for(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let body = json!({
        "scope": {"kind": "village"},
        "signed": {"paper": "a4"},
    });
    let reply = h.post(REGISTER, &admin, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[sqlx::test]
async fn one_family_per_page_keeps_the_numbers_going(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    neighbours(&h, &admin).await;
    let body = json!({"scope": {"kind": "village"}, "family_per_page": true});
    let reply = h.post(REGISTER, &admin, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let pages = pdf_text(&reply.bytes);
    let families = [
        &NEIGHBOURS[..1],
        &NEIGHBOURS[1..6],
        &NEIGHBOURS[6..7],
        &NEIGHBOURS[7..],
    ];
    assert_eq!(pages.len(), families.len(), "{pages:?}");
    let mut number = 0;
    for (page, family) in pages.iter().zip(families) {
        let words = page.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(words.contains(&numbered(16)), "{words}");
        for name in NEIGHBOURS {
            let here = family.contains(&name);
            assert_eq!(words.contains(name), here, "{name}: {words}");
        }
        for name in family {
            number += 1;
            let line = format!(" {number} {name} ");
            assert!(words.contains(&line), "no{line}in {words}");
        }
    }
    let text = pages.join("\n");
    assert_eq!(text.matches("Mengetahui").count(), 1);
    assert!(pages[3].contains("Mengetahui"));
}

#[sqlx::test]
async fn a_scope_holds_nobody_else(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    neighbours(&h, &admin).await;
    let mawar = hamlet(&h, "Mawar").await;
    let melati = hamlet(&h, "Melati").await;
    for (scope, subtitle, held) in [
        (
            rt_scope(h.rt(1, 3).await),
            "Dusun Mawar, RW 001, RT 003, per 25 November 2026",
            &NEIGHBOURS[1..7],
        ),
        (
            json!({"kind": "hamlet", "id": mawar}),
            "Dusun Mawar, per 25 November 2026",
            &NEIGHBOURS[..7],
        ),
        (
            json!({"kind": "hamlet", "id": melati}),
            "Dusun Melati, per 25 November 2026",
            &NEIGHBOURS[7..],
        ),
    ] {
        let text = text_of(&register(&h, &admin, scope).await);
        assert!(text.contains(subtitle), "{subtitle}: {text}");
        assert_in_order(&text, held);
        for name in NEIGHBOURS {
            assert_eq!(text.contains(name), held.contains(&name), "{name}: {text}");
        }
    }
    // Nobody lives there: a book that says so.
    let empty = text_of(&register(&h, &admin, rt_scope(h.rt(1, 2).await)).await);
    assert!(empty.contains("Nihil"), "{empty}");
    assert!(empty.contains("Mengetahui"), "{empty}");
}

#[sqlx::test]
async fn a_scope_that_is_no_hamlet_or_rt_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for scope in [
        rt_scope(Uuid::nil()),
        json!({"kind": "hamlet", "id": Uuid::nil()}),
        // Each is a unit, of the other level.
        rt_scope(hamlet(&h, "Mawar").await),
        json!({"kind": "hamlet", "id": h.rt(1, 1).await}),
    ] {
        let reply = register(&h, &admin, scope).await;
        assert_problem(&reply, StatusCode::NOT_FOUND, "region_unit_not_found");
    }
    for body in [
        json!({}),
        json!({"scope": {"kind": "rw", "id": Uuid::nil()}}),
        // An id that a scope does not take must not widen it to the Village.
        json!({"scope": {"kind": "village", "id": h.rt(1, 1).await}}),
        json!({"scope": {"kind": "rt", "id": h.rt(1, 1).await, "hamlet": Uuid::nil()}}),
    ] {
        let reply = h.post(REGISTER, &admin, body).await;
        assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");
    }
    assert_eq!(prints(&h).await, []);
}

#[sqlx::test]
async fn whoever_died_left_or_was_voided_is_not_in_the_register(pool: PgPool) {
    let v = Village::new(pool).await;
    let mut wrong = v.birth("2026-11-05").await;
    wrong["child"]["name"] = "Salah Ketik".into();
    let wrong = v.record("births", &wrong).await;
    v.voided(&wrong).await;
    v.record("deaths", &v.death(&v.couple, 1, "2026-11-10").await)
        .await;
    v.record("departures", &v.departure(&v.alone, "2026-11-12").await)
        .await;
    let text = text_of(&register(&v.h, &v.admin, json!({"kind": "village"})).await);
    for (name, there) in [
        ("Sutrisno", true),
        ("Budi", true),
        ("Wagiyem", false),
        ("Kartini", false),
        ("Salah Ketik", false),
    ] {
        assert_eq!(text.contains(name), there, "{name}: {text}");
    }
}

#[sqlx::test]
async fn the_register_needs_the_numbers_permission_and_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let village = json!({"kind": "village"});
    let reader = h.session(&[Permission::ResidentRead]).await;
    let reply = register(&h, &reader, village.clone()).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "permission_denied");
    let holder = h.session(&[Permission::ResidentSensitive]).await;
    h.clock.advance(Duration::minutes(11));
    let reply = register(&h, &holder, village).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");
    assert_eq!(prints(&h).await, []);
}

#[sqlx::test]
async fn a_printed_register_says_that_it_held_full_numbers(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    neighbours(&h, &admin).await;
    let rt = h.rt(1, 3).await;
    let mawar = hamlet(&h, "Mawar").await;
    for scope in [
        rt_scope(rt),
        json!({"kind": "hamlet", "id": mawar}),
        json!({"kind": "village"}),
    ] {
        let reply = register(&h, &admin, scope).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    let entries = prints(&h).await;
    let full = json!({"field": "full_numbers", "before": null, "after": true});
    let expected = [
        (
            json!([{"field": "rt_id", "before": null, "after": rt}, full]),
            6,
        ),
        (
            json!([{"field": "hamlet_id", "before": null, "after": mawar}, full]),
            7,
        ),
        (json!([full]), 8),
    ];
    assert_eq!(entries.len(), expected.len());
    for ((id, summary, changes, residents), (wanted, held)) in entries.iter().zip(expected) {
        assert_eq!(id, "resident_register");
        assert_eq!(summary, "Printed a Resident Register");
        assert_eq!(*changes, wanted);
        assert_eq!(residents.len(), held, "{changes}");
    }
    // It is told in the history of everyone in it.
    let id: Uuid = sqlx::query_scalar("SELECT id FROM residents WHERE name = 'Sutrisno'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let path = format!("/api/admin/population/residents/{id}/print");
    let text = text_of(&h.post(&path, &admin, json!({})).await);
    assert!(text.contains("Dicetak: Buku induk penduduk"), "{text}");
}
