//! The prints about people (D-62, D-77, D-88, D-94).

mod common;
mod population_harness;

use axum::http::{StatusCode, header};
use common::{assert_golden, pdf_text};
use population_harness::{
    CARD, Harness, Reply, SUTRISNO, Session, WAGIYEM, add, assert_problem, child, family,
};
use pranata::access::Permission;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

/// The dataset's own Village name may not appear in this repository.
async fn invented_village(h: &Harness) {
    sqlx::query(
        "UPDATE village SET name = 'Contoh', district = 'Contoh Hilir',
         regency = 'Kabupaten Contoh'",
    )
    .execute(&h.pool)
    .await
    .unwrap();
}

async fn print(h: &Harness, session: &Session, rt: &Value, paper: &str) -> Reply {
    let path = format!(
        "/api/admin/population/rts/{}/check-list",
        rt.as_str().unwrap()
    );
    let reply = h.post(&path, session, json!({"paper": paper})).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply
}

/// The example Family and one more at RT 3 of RW 1; answers with the RT.
async fn two_families(h: &Harness, session: &Session) -> Value {
    let mut example = family(h).await;
    add(&mut example, child("Budi Santoso"));
    let other = json!({
        "id": Uuid::new_v4(),
        "rt_id": h.rt(1, 3).await,
        "address": "Jl. Melati 2",
        "members": [{"name": "Kartini", "sex": "female", "relationship": "head"}],
    });
    h.save(session, &example).await;
    h.save(session, &other).await;
    example["rt_id"].clone()
}

#[sqlx::test]
async fn the_check_list_holds_no_number(pool: PgPool) {
    let h = Harness::new(pool).await;
    invented_village(&h).await;
    let admin = h.admin().await;
    let rt = two_families(&h, &admin).await;

    let reply = print(&h, &admin, &rt, "f4").await;
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"daftar-periksa-rw-001-rt-003.pdf\""
    );
    let text = pdf_text(&reply.bytes).join("\n");
    // Neither a whole number nor what a masked one shows of it.
    let mut run = 0;
    for character in text.chars() {
        run = if character.is_ascii_digit() {
            run + 1
        } else {
            0
        };
        assert!(run < 6, "six digits in a row: {text}");
    }
    for number in [CARD, SUTRISNO, WAGIYEM] {
        assert!(!text.contains(&number[..6]), "{text}");
    }
    for expected in [
        "Sutrisno",
        "Wagiyem",
        "Budi Santoso",
        "Kartini",
        "Jl. Melati 7",
        "12-03-1980",
        "Kepala Keluarga",
        "Istri",
        "Perbaikan",
        "Belum tercatat",
        "Ketua RT",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    assert_golden("check-list", &reply.bytes);
}

#[sqlx::test]
async fn a_print_is_recorded(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let rt = two_families(&h, &admin).await;
    // Neither of these is on the paper: a Family of another RT, and a member
    // who died.
    let mut elsewhere = family(&h).await;
    elsewhere["rt_id"] = json!(h.rt(2, 1).await);
    elsewhere["card_number"] = Value::Null;
    elsewhere["members"] = json!([{"name": "Joko", "sex": "male", "relationship": "head"}]);
    h.save(&admin, &elsewhere).await;
    sqlx::query("UPDATE residents SET state = 'died' WHERE name = 'Budi Santoso'")
        .execute(&h.pool)
        .await
        .unwrap();
    print(&h, &admin, &rt, "a4").await;

    let entries: Vec<(String, String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT action, object_id, summary, changes, resident_ids
         FROM audit_entries WHERE object_type = 'population_print'",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap();
    let [(action, object_id, summary, changes, residents)] = &entries[..] else {
        panic!("one entry: {entries:?}");
    };
    assert_eq!(
        (action.as_str(), object_id.as_str(), summary.as_str()),
        ("print", "check_list", "Printed a Check List")
    );
    assert_eq!(
        *changes,
        json!([
            {"field": "rt_id", "before": null, "after": rt},
            {"field": "full_numbers", "before": null, "after": false},
        ])
    );
    let mut printed = residents.clone();
    printed.sort();
    let mut on_paper: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM residents
         WHERE name IN ('Sutrisno', 'Wagiyem', 'Kartini')",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap();
    on_paper.sort();
    assert_eq!(on_paper.len(), 3);
    assert_eq!(printed, on_paper);
}

#[sqlx::test]
async fn a_check_list_prints_on_a_locked_baseline_and_without_families(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let empty = json!(h.rt(1, 1).await);
    h.lock_baseline().await;
    let reply = print(&h, &admin, &empty, "f4").await;
    let text = pdf_text(&reply.bytes).join("\n");
    assert!(text.contains("Belum tercatat"), "{text}");

    let unknown = format!("/api/admin/population/rts/{}/check-list", Uuid::nil());
    let reply = h.post(&unknown, &admin, json!({})).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "region_unit_not_found");
}

/// Each block is one Family; a page break inside one would part its members
/// from their head on the RT head's clipboard.
#[sqlx::test]
async fn a_family_stays_on_one_page_unless_it_is_longer_than_one(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let rt = json!(h.rt(1, 3).await);
    for number in 10..40 {
        let mut members = vec![json!({
            "name": format!("Kepala {number}"), "sex": "male", "relationship": "head",
        })];
        for name in ["Anak", "Cucu", "Bungsu"] {
            members.push(child(&format!("{name} {number}")));
        }
        let family = json!({
            "id": Uuid::new_v4(), "rt_id": rt,
            "address": format!("Jl. {number}"), "members": members,
        });
        h.save(&admin, &family).await;
    }
    // Forty members with names that wrap: more than one page holds.
    let long = "Panjang Sekali ".repeat(6);
    let mut members = vec![json!({"name": "Kepala Besar", "sex": "male", "relationship": "head"})];
    // Each name starts and ends with its number.
    members.extend((10..49).map(|number| child(&format!("A{number} {long}Z{number}"))));
    let family =
        json!({"id": Uuid::new_v4(), "rt_id": rt, "address": "Jl. 99", "members": members});
    h.save(&admin, &family).await;

    let pages = pdf_text(&print(&h, &admin, &rt, "a4").await.bytes);
    assert!(pages.len() > 3);
    for number in 10..40 {
        let page = |name: &str| {
            let wanted = format!("{name} {number}");
            pages.iter().position(|page| page.contains(&wanted))
        };
        assert_eq!(page("Kepala"), page("Bungsu"), "family {number} is split");
    }
    for number in 10..49 {
        let page = |mark: char| {
            let wanted = format!("{mark}{number}");
            pages.iter().position(|page| page.contains(&wanted))
        };
        assert!(page('A').is_some(), "member {number} is missing");
        assert_eq!(page('A'), page('Z'), "member {number} is split");
    }
}

const RESIDENTS_PRINT: &str = "/api/admin/population/residents/print";

async fn list(h: &Harness, session: &Session, body: Value) -> Reply {
    h.post(RESIDENTS_PRINT, session, body).await
}

async fn hamlet(h: &Harness, name: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM region_units WHERE level = 'hamlet' AND name = $1")
        .bind(name)
        .fetch_one(&h.pool)
        .await
        .unwrap()
}

/// A child born on `date`.
fn born(name: &str, sex: &str, date: &str) -> Value {
    json!({"name": name, "sex": sex, "relationship": "child", "birth_date": date})
}

/// The example Family with two children under five and a schoolchild, and a
/// toddler in the other Hamlet. Answers with the example as stored.
async fn toddlers(h: &Harness, session: &Session) -> Value {
    let mut example = family(h).await;
    add(&mut example, born("Budi Santoso", "male", "2023-05-02"));
    add(&mut example, born("Sari Santoso", "female", "2025-01-09"));
    add(&mut example, born("Tono Santoso", "male", "2015-08-17"));
    let other = json!({
        "id": Uuid::new_v4(),
        "rt_id": h.rt(2, 1).await,
        "members": [
            {"name": "Kartini", "sex": "female", "relationship": "head"},
            born("Dewi", "female", "2024-02-02"),
        ],
    });
    let example = h.save(session, &example).await;
    h.save(session, &other).await;
    example
}

/// Every print's entry: which one, its changes and whom it names.
async fn prints(h: &Harness) -> Vec<(String, String, Value, Vec<Uuid>)> {
    sqlx::query_as(
        "SELECT object_id, summary, changes, resident_ids FROM audit_entries
         WHERE action = 'print' ORDER BY id",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap()
}

async fn ids_of(h: &Harness, names: &[&str]) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM residents WHERE name = ANY($1)")
        .bind(names)
        .fetch_all(&h.pool)
        .await
        .unwrap();
    ids.sort();
    assert_eq!(ids.len(), names.len());
    ids
}

fn text_of(reply: &Reply) -> String {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    pdf_text(&reply.bytes).join("\n")
}

/// Six digits in a row are a whole number or what a masked one shows.
fn holds_digits(text: &str) -> bool {
    let mut run = 0;
    text.chars().any(|character| {
        run = if character.is_ascii_digit() {
            run + 1
        } else {
            0
        };
        run >= 6
    })
}

#[sqlx::test]
async fn a_filtered_list_prints_with_its_title(pool: PgPool) {
    let h = Harness::new(pool).await;
    invented_village(&h).await;
    let admin = h.admin().await;
    toddlers(&h, &admin).await;
    let filter = json!({"hamlet_id": hamlet(&h, "Mawar").await, "age_to": 4});

    let reply = list(
        &h,
        &admin,
        json!({"filter": filter, "title": " Balita Dusun Mawar "}),
    )
    .await;
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"daftar-penduduk.pdf\""
    );
    let text = text_of(&reply);
    for expected in [
        "Balita Dusun Mawar",
        "Dusun Mawar; umur sampai 4 tahun",
        "Nama",
        "L/P",
        "Tanggal lahir",
        "Umur",
        "Hubungan",
        "Alamat",
        "RT/RW",
        "Dusun",
        "Budi Santoso",
        "Sari Santoso",
        "003/001",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    for absent in ["Tono", "Dewi", "NIK", "Sutrisno"] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }
    assert!(!holds_digits(&text), "{text}");
    assert_golden("resident-list", &reply.bytes);

    // Without a title it has the plain one.
    let reply = list(&h, &admin, json!({"filter": {}, "title": "  "})).await;
    let text = text_of(&reply);
    for expected in ["Daftar Penduduk", "Semua penduduk", "Dewi", "Sutrisno"] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    let long = "a".repeat(81);
    let reply = list(&h, &admin, json!({"filter": {}, "title": long})).await;
    assert_problem(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(reply.body["errors"][0]["code"], "text_too_long");
}

#[sqlx::test]
async fn a_list_with_numbers_needs_more(pool: PgPool) {
    let h = Harness::new(pool).await;
    invented_village(&h).await;
    let admin = h.admin().await;
    toddlers(&h, &admin).await;
    let body = json!({"filter": {"rt_id": h.rt(1, 3).await}, "with_numbers": true});

    let reader = h.session(&[Permission::ResidentRead]).await;
    let reply = list(&h, &reader, body.clone()).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "permission_denied");

    let holder = h.session(&[Permission::ResidentSensitive]).await;
    h.clock.advance(Duration::minutes(11));
    let reply = list(&h, &holder, body.clone()).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");
    // Without numbers nobody is asked again.
    let plain = json!({"filter": body["filter"]});
    assert_eq!(list(&h, &holder, plain).await.status, StatusCode::OK);
    assert_eq!(prints(&h).await.len(), 1);

    let reply = list(&h, &h.session(&[Permission::ResidentSensitive]).await, body).await;
    let text = text_of(&reply);
    for expected in ["NIK", "Nomor KK", SUTRISNO, WAGIYEM, CARD] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    assert_golden("resident-list-numbers", &reply.bytes);
}

#[sqlx::test]
async fn the_print_records_its_filter_and_people(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    toddlers(&h, &admin).await;
    let mawar = hamlet(&h, "Mawar").await;
    let body = json!({
        "filter": {"text": "santoso", "hamlet_id": mawar, "sex": "male", "age_to": 4},
        "title": "Untuk Sutrisno",
        "with_numbers": true,
    });
    assert_eq!(list(&h, &admin, body).await.status, StatusCode::OK);

    let entries = prints(&h).await;
    let [(object_id, summary, changes, residents)] = &entries[..] else {
        panic!("one entry: {entries:?}");
    };
    assert_eq!(
        (object_id.as_str(), summary.as_str()),
        ("resident_list", "Printed a resident list")
    );
    // Neither the title nor the search text, either of which may name someone.
    let set = |field: &str, after: Value| json!({"field": field, "before": null, "after": after});
    assert_eq!(
        *changes,
        json!([
            set("text", "used".into()),
            set("hamlet_id", mawar.to_string().into()),
            set("sex", "male".into()),
            set("age_to", 4.into()),
            set("full_numbers", true.into()),
        ])
    );
    assert_eq!(*residents, ids_of(&h, &["Budi Santoso"]).await);
}

/// A list printed from a complete number confirms it as a search does, and the
/// number is neither on the paper nor in the log.
#[sqlx::test]
async fn a_list_from_a_complete_number_leaves_the_trace_of_a_search(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    toddlers(&h, &admin).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let matched = async || -> Vec<(String, Vec<Uuid>)> {
        sqlx::query_as("SELECT summary, resident_ids FROM audit_entries WHERE action = 'reveal'")
            .fetch_all(&h.pool)
            .await
            .unwrap()
    };

    let body = json!({"filter": {"text": CARD, "sex": "female"}});
    let reply = list(&h, &reader, body.clone()).await;
    let text = text_of(&reply);
    assert!(text.contains("satu nomor lengkap"), "{text}");
    assert!(!holds_digits(&text), "{text}");
    let traced = matched().await;
    let [(summary, residents)] = &traced[..] else {
        panic!("one entry: {traced:?}");
    };
    assert_eq!(summary, "Matched the number of a family in a search");
    assert_eq!(residents.len(), 5);
    let entries = prints(&h).await;
    assert_eq!(entries[0].2[0]["after"], "complete_number");
    assert!(!entries[0].2.to_string().contains(CARD));

    // Who may see numbers leaves none.
    assert_eq!(list(&h, &admin, body).await.status, StatusCode::OK);
    assert_eq!(matched().await.len(), 1);
}

#[sqlx::test]
async fn an_empty_result_is_not_printed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    toddlers(&h, &admin).await;
    let reply = list(&h, &admin, json!({"filter": {"age_from": 100}})).await;
    assert_problem(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "validation_failed",
    );
    assert_eq!(
        reply.body["errors"],
        json!([{"field": "filter", "code": "nobody_matches"}])
    );
    assert_eq!(prints(&h).await, []);
}
