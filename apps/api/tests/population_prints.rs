//! The prints about people (D-62, D-77, D-88, D-94).

mod common;
mod population_harness;

use axum::http::{StatusCode, header};
use common::{assert_golden, pdf_text};
use population_harness::{
    CARD, FAMILIES, Harness, Reply, SUTRISNO, Session, WAGIYEM, add, assert_problem, child, family,
    invented_village,
    locked::{Village, founding, header as on_day, heads, moving},
    prints, text_of,
};
use pranata::access::Permission;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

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

const RESIDENTS: &str = "/api/admin/population/residents";
const RESIDENTS_PRINT: &str = "/api/admin/population/residents/print";

async fn list(h: &Harness, session: &Session, body: Value) -> Reply {
    h.post(RESIDENTS_PRINT, session, body).await
}

async fn record_of(h: &Harness, session: &Session, id: &Value) -> Reply {
    let path = format!(
        "/api/admin/population/residents/{}/print",
        id.as_str().unwrap()
    );
    h.post(&path, session, json!({"paper": "f4"})).await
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
    // Nobody checks a title for `resident.sensitive`, and it is not masked.
    let number = "Untuk 999999 120380 0001";
    for (title, code) in [(long.as_str(), "text_too_long"), (number, "number_in_text")] {
        let reply = list(&h, &admin, json!({"filter": {}, "title": title})).await;
        assert_problem(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            reply.body["errors"],
            json!([{"field": "title", "code": code}])
        );
    }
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

/// Give every entry about people a moment of its own, which a golden text can
/// hold: a day apart from 1 November 2026, 09:30 in the Village.
async fn date_the_log(h: &Harness) {
    sqlx::query(
        "UPDATE audit_entries SET at = timestamptz '2026-11-01 02:30:00Z'
             + make_interval(days => n::int - 1)
         FROM (SELECT id, row_number() OVER (ORDER BY at, id) AS n FROM audit_entries
               WHERE resident_ids <> '{}') numbered
         WHERE audit_entries.id = numbered.id",
    )
    .execute(&h.pool)
    .await
    .unwrap();
}

async fn role_of(h: &Harness, session: &Session, name: &str) {
    let renamed = sqlx::query(
        "UPDATE roles SET name = $2 WHERE id =
             (SELECT u.role_id FROM users u JOIN sessions s ON s.user_id = u.id
              WHERE s.csrf_token = $1)",
    )
    .bind(&session.csrf)
    .bind(name)
    .execute(&h.pool)
    .await
    .unwrap();
    assert_eq!(renamed.rows_affected(), 1);
}

#[sqlx::test]
async fn one_person_gets_their_own_data(pool: PgPool) {
    let h = Harness::new(pool).await;
    invented_village(&h).await;
    let admin = h.admin().await;
    role_of(&h, &admin, "Operator Desa").await;
    let mut form = family(&h).await;
    form["members"][1] = json!({
        "nik": WAGIYEM, "name": "Wagiyem", "sex": "female", "relationship": "wife",
        "birth_date": "1983-07-15", "birth_place": "Desa Contoh", "citizenship": "wni",
        "religion": "islam", "education": "senior", "occupation": 9,
        "marital_status": "married", "reads": "l", "father_name": "Kromo",
        "mother_name": "Ngatinem", "notes": "Pindahan dari desa lain",
    });
    add(&mut form, born("Budi Santoso", "male", "2023-05-02"));
    let stored = h.save(&admin, &form).await;
    date_the_log(&h).await;
    let wagiyem = &stored["members"][1]["id"];

    let reply = record_of(&h, &admin, wagiyem).await;
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"data-warga.pdf\""
    );
    let text = text_of(&reply);
    for expected in [
        "Data dan Riwayat Warga",
        "Wagiyem",
        WAGIYEM,
        CARD,
        "Perempuan",
        "15-07-1983",
        "Desa Contoh",
        "WNI",
        "Islam",
        "Kromo",
        "Ngatinem",
        "Pindahan dari desa lain",
        "Jl. Melati 7",
        "003/001",
        "Mawar",
        "Istri",
        "01-11-2026 09:30",
        "Dicatat",
        "Operator Desa",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    // Nothing of anyone else in the Family.
    for absent in ["Sutrisno", "Budi", SUTRISNO] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }
    assert_golden("resident-record", &reply.bytes);

    // The print is recorded after it is made, so it does not list itself; the
    // next one tells of it.
    assert!(!text.contains("Dicetak: "), "{text}");
    let entries = prints(&h).await;
    let id = Uuid::parse_str(wagiyem.as_str().unwrap()).unwrap();
    assert_eq!(
        entries,
        [(
            "resident_record".to_owned(),
            "Printed a resident's data".to_owned(),
            json!([{"field": "full_numbers", "before": null, "after": true}]),
            vec![id],
        )]
    );
    let text = text_of(&record_of(&h, &admin, wagiyem).await);
    assert!(text.contains("Dicetak: Data dan riwayat warga"), "{text}");

    h.clock.advance(Duration::minutes(11));
    let reply = record_of(&h, &admin, wagiyem).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");
    let unknown = record_of(&h, &h.admin().await, &json!(Uuid::nil())).await;
    assert_problem(&unknown, StatusCode::NOT_FOUND, "resident_not_found");
}

#[sqlx::test]
async fn three_users_all_appear(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let stored = h.save(&admin, &family(&h).await).await;
    let id = stored["members"][0]["id"].clone();

    let writer = h.session(&[Permission::ResidentWrite]).await;
    let viewer = h.session(&[Permission::ResidentSensitive]).await;
    let printer = h.session(&[Permission::ResidentRead]).await;
    role_of(&h, &writer, "Kaur Contoh").await;
    role_of(&h, &viewer, "Kasi Contoh").await;
    role_of(&h, &printer, "Staf Contoh").await;

    let mut changed = h.form(&writer, &stored["id"]).await;
    changed["address"] = "Jl. Melati 9".into();
    changed["members"][0]["name"] = "Sutrisno Hadi".into();
    changed["members"][0]["birth_place"] = "Desa Contoh".into();
    let path = format!("{FAMILIES}/{}", stored["id"].as_str().unwrap());
    assert_eq!(h.put(&path, &writer, changed).await.status, StatusCode::OK);
    let reveal = format!(
        "/api/admin/population/residents/{}/reveal",
        id.as_str().unwrap()
    );
    assert_eq!(
        h.post(&reveal, &viewer, json!({})).await.status,
        StatusCode::OK
    );
    let rt_list = json!({"filter": {"text": "sutrisno"}});
    assert_eq!(list(&h, &printer, rt_list).await.status, StatusCode::OK);
    date_the_log(&h).await;

    let text = text_of(&record_of(&h, &admin, &id).await);
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("-11-2026"))
        .collect();
    let line = |role: &str, what: &str| {
        lines
            .iter()
            .any(|line| line.contains(role) && line.contains(what))
    };
    // The writer opened the form, then saved it.
    assert!(line("Kaur Contoh", "Nomor ditampilkan"), "{text}");
    assert!(line("Kaur Contoh", "Diubah: Alamat"), "{text}");
    assert!(line("Kaur Contoh", "Diubah: Nama, Tempat lahir"), "{text}");
    assert!(line("Kasi Contoh", "Nomor ditampilkan"), "{text}");
    assert!(line("Staf Contoh", "Dicetak: Daftar penduduk"), "{text}");
    // The Role, never the User's name; and no value of the change.
    let names: Vec<String> = sqlx::query_scalar("SELECT display_name FROM users")
        .fetch_all(&h.pool)
        .await
        .unwrap();
    assert!(
        names.iter().all(|name| !text.contains(name.as_str())),
        "{text}"
    );
    assert!(!text.contains("Melati 7"), "{text}");
}

/// Who held a Role once still has one; an entry of nobody is the system's. A
/// move tells nothing of either Family, and the one left empty is no deletion
/// of this person.
#[sqlx::test]
async fn the_history_follows_a_person_into_another_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    role_of(&h, &admin, "Operator Desa").await;
    let joined = h.save(&admin, &family(&h).await).await;
    let alone = json!({
        "id": Uuid::new_v4(), "rt_id": h.rt(1, 1).await,
        "members": [{"name": "Kartini", "sex": "female", "relationship": "head"}],
    });
    let alone = h.save(&admin, &alone).await;
    let id = alone["members"][0]["id"].clone();
    let path = format!(
        "/api/admin/population/residents/{}/transfer",
        id.as_str().unwrap()
    );
    let body = json!({
        "family_id": joined["id"], "relationship": "relative",
        "updated_at": alone["updated_at"],
    });
    assert_eq!(h.post(&path, &admin, body).await.status, StatusCode::OK);
    sqlx::query("UPDATE users SET is_active = false")
        .execute(&h.pool)
        .await
        .unwrap();
    let other = h.admin().await;
    sqlx::query(
        "UPDATE audit_entries SET actor = NULL, actor_role = NULL
         WHERE summary = 'Created family'",
    )
    .execute(&h.pool)
    .await
    .unwrap();

    let text = text_of(&record_of(&h, &other, &id).await);
    for expected in ["Sistem", "Operator Desa", "Dipindahkan ke keluarga lain"] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    // Deleting the Family they left is no line of theirs.
    for absent in ["Sutrisno", "Wagiyem", "Tindakan lain", "Dihapus"] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }
}

/// Someone recorded by the save that also changed the Family's card never had
/// what was there before, so their history tells of no change.
#[sqlx::test]
async fn who_is_recorded_as_the_card_changes_has_no_change_of_it(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let stored = h.save(&admin, &family(&h).await).await;
    let mut changed = h.form(&admin, &stored["id"]).await;
    changed["address"] = "Jl. Melati 9".into();
    add(&mut changed, child("Budi"));
    let path = format!("{FAMILIES}/{}", stored["id"].as_str().unwrap());
    let reply = h.put(&path, &admin, changed).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let budi = text_of(&record_of(&h, &admin, &reply.body["members"][2]["id"]).await);
    assert!(budi.contains("Dicatat"), "{budi}");
    assert!(!budi.contains("Diubah"), "{budi}");
    let head = text_of(&record_of(&h, &admin, &reply.body["members"][0]["id"]).await);
    assert!(head.contains("Diubah: Alamat"), "{head}");
}

/// Removed by one User and put back under the same id by another who keeps
/// their own version: the paper says so between the two recordings.
#[sqlx::test]
async fn a_person_who_came_back_reads_that_they_were_removed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let stored = h.save(&admin, &family(&h).await).await;
    let path = format!("{FAMILIES}/{}", stored["id"].as_str().unwrap());
    let mut mine = h.form(&admin, &stored["id"]).await;
    let mut theirs = h.form(&admin, &stored["id"]).await;
    theirs["members"].as_array_mut().unwrap().remove(1);
    let reply = h.put(&path, &admin, theirs).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    mine["updated_at"] = reply.body["updated_at"].clone();
    let reply = h.put(&path, &admin, mine).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let text = text_of(&record_of(&h, &admin, &stored["members"][1]["id"]).await);
    // The words of the history's lines, in their order.
    let told: Vec<&str> = text
        .lines()
        .filter_map(|line| {
            ["Dicatat", "Dihapus"]
                .into_iter()
                .find(|what| line.contains(what))
        })
        .collect();
    assert_eq!(told, ["Dicatat", "Dihapus", "Dicatat"], "{text}");
}

/// The save that records someone and puts the others in another order moved
/// nothing of theirs.
#[sqlx::test]
async fn who_is_recorded_as_the_card_is_reordered_has_no_change_of_it(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut form = family(&h).await;
    add(&mut form, child("Tono"));
    let stored = h.save(&admin, &form).await;
    let mut changed = h.form(&admin, &stored["id"]).await;
    changed["members"].as_array_mut().unwrap().swap(1, 2);
    add(&mut changed, child("Budi"));
    let path = format!("{FAMILIES}/{}", stored["id"].as_str().unwrap());
    let reply = h.put(&path, &admin, changed).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let budi = text_of(&record_of(&h, &admin, &reply.body["members"][3]["id"]).await);
    assert!(budi.contains("Dicatat"), "{budi}");
    assert!(!budi.contains("urutan"), "{budi}");
    let head = text_of(&record_of(&h, &admin, &reply.body["members"][0]["id"]).await);
    assert!(head.contains("Diubah: urutan di Kartu Keluarga"), "{head}");
}

/// RT numbers start again in each RW, so an RT is named with what it lies in.
#[sqlx::test]
async fn a_list_of_an_rt_names_its_whole_place(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    toddlers(&h, &admin).await;
    let rt = h.rt(1, 3).await;
    for filter in [
        json!({"rt_id": rt}),
        json!({"rt_id": rt, "hamlet_id": hamlet(&h, "Mawar").await}),
    ] {
        let text = text_of(&list(&h, &admin, json!({"filter": filter})).await);
        assert!(text.contains("Dusun Mawar, RW 001, RT 003"), "{text}");
        assert_eq!(text.matches("Dusun Mawar").count(), 1, "{text}");
    }

    h.drop_rws().await;
    let text = text_of(&list(&h, &admin, json!({"filter": {"rt_id": rt}})).await);
    assert!(text.contains("Dusun Mawar, RT 003"), "{text}");
    // Nor has the table a column for RWs.
    assert!(!text.contains("RW"), "{text}");
    assert!(text.contains("Alamat RT Dusun"), "{text}");
}

/// A newborn's months: born, gone by mistake, moved along with their Family,
/// seen by a death that changes only their relationship, and taken into a new
/// Family. Answers with their id.
async fn a_life_of_changes(v: &Village) -> Value {
    let born = v.record("births", &v.birth("2026-11-02").await).await;
    let sari = born["people"][0]["id"].clone();
    let family = v.family(&v.couple["id"]).await;
    let departure = json!({
        "header": on_day("2026-11-12"), "to": "Pekanbaru", "family": family["id"],
        "updated_at": family["updated_at"], "residents": [sari],
    });
    let departure = v.record("departures", &departure).await;
    v.voided(&departure).await;
    // Dated before the voided departure, though recorded after it.
    let rt = v.h.rt(2, 1).await;
    let moved = moving(v, &[&v.couple["id"]], rt, "2026-11-05").await;
    v.record("moves", &moved).await;
    // The head dies: Wagiyem follows, and Sari only gets another relationship.
    let family = v.family(&v.couple["id"]).await;
    let members = &family["members"];
    let others = json!([
        {"resident": members[2]["id"], "relationship": "child"},
        {"resident": sari, "relationship": "relative"},
    ]);
    let new_head = heads(v, &v.couple["id"], &members[1]["id"], others).await;
    let death = json!({
        "header": on_day("2026-11-15"), "resident": members[0]["id"],
        "updated_at": family["updated_at"], "place": "RSUD", "new_head": new_head,
    });
    v.record("deaths", &death).await;
    let (wagiyem, rt) = (family["members"][1]["id"].clone(), v.h.rt(1, 2).await);
    let movers = [(&wagiyem, "head"), (&sari, "child")];
    // Budi stays behind and heads what is left.
    let mut split = founding(v, &[&v.couple["id"]], &movers, rt, "2026-11-20").await;
    let budi = &family["members"][2]["id"];
    split["new_heads"] = json!([heads(v, &v.couple["id"], budi, json!([])).await]);
    let split = v.record("regroups", &split).await;
    // Where the new Family went later says nothing about where it was founded.
    let founded = split["families"]
        .as_array()
        .unwrap()
        .iter()
        .find(|family| family["created"] == true)
        .unwrap()["family"]["id"]
        .clone();
    let rt = v.h.rt(1, 1).await;
    let moved = moving(v, &[&founded], rt, "2026-11-24").await;
    v.record("moves", &moved).await;
    sari
}

fn event(kind: &str, happened_on: &str, place: &str, voided: bool) -> Value {
    json!({
        "kind": kind, "happened_on": happened_on, "place": place, "record_correction": false,
        "voided": voided,
    })
}

/// The lines of the table of events, all in November 2026.
fn events_on_paper(text: &str) -> Vec<String> {
    let lines = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "));
    lines
        .skip_while(|line| line != "Peristiwa dan perpindahan")
        .take_while(|line| line != "Riwayat penggunaan data")
        .filter(|line| line.contains("-11-2026"))
        .collect()
}

#[sqlx::test]
async fn a_persons_events_are_read_in_order_of_date(pool: PgPool) {
    let v = Village::new(pool).await;
    let sari = a_life_of_changes(&v).await;
    let path = format!("{RESIDENTS}/{}", sari.as_str().unwrap());
    let reply = v.h.get(&path, &v.admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body["events"],
        json!([
            event("birth", "2026-11-02", "Dusun Mawar, RW 001, RT 003", false),
            event("move", "2026-11-05", "Dusun Melati, RW 002, RT 001", false),
            event("departure", "2026-11-12", "Pekanbaru", true),
            event(
                "regroup",
                "2026-11-20",
                "Dusun Mawar, RW 001, RT 002",
                false
            ),
            event("move", "2026-11-24", "Dusun Mawar, RW 001, RT 001", false),
        ])
    );
}

#[sqlx::test]
async fn a_persons_print_shows_their_events_and_nobody_else(pool: PgPool) {
    let v = Village::new(pool).await;
    invented_village(&v.h).await;
    role_of(&v.h, &v.admin, "Operator Desa").await;
    let sari = a_life_of_changes(&v).await;
    date_the_log(&v.h).await;

    let reply = record_of(&v.h, &v.admin, &sari).await;
    let text = text_of(&reply);
    assert_eq!(
        events_on_paper(&text),
        [
            "02-11-2026 Kelahiran Tinggal di Dusun Mawar, RW 001, RT 003",
            "05-11-2026 Pindah RT Tinggal di Dusun Melati, RW 002, RT 001",
            "12-11-2026 Kepindahan (dibatalkan) Ke Pekanbaru",
            "20-11-2026 Pindah keluarga Tinggal di Dusun Mawar, RW 001, RT 002",
            "24-11-2026 Pindah RT Tinggal di Dusun Mawar, RW 001, RT 001",
        ],
        "{text}"
    );
    // The death that only changed a relationship is no event of theirs, the
    // reason of the void is not told, and nobody else is named.
    for absent in [
        "Kematian",
        "RSUD",
        "Salah catat",
        "Sutrisno",
        "Wagiyem",
        "Budi",
    ] {
        assert!(!text.contains(absent), "{absent} is there: {text}");
    }
    let names: Vec<String> = sqlx::query_scalar("SELECT display_name FROM users")
        .fetch_all(&v.h.pool)
        .await
        .unwrap();
    assert!(
        names.iter().all(|name| !text.contains(name.as_str())),
        "{text}"
    );
    for expected in [
        "Peristiwa dan perpindahan",
        "Dicatat: Kelahiran",
        "Dibatalkan: Kepindahan",
        "Operator Desa",
    ] {
        assert!(text.contains(expected), "{expected} is missing: {text}");
    }
    assert_golden("resident-record-events", &reply.bytes);
}

/// Someone who was missing in the records did not arrive, and who should never
/// have been there did not leave (D-80).
#[sqlx::test]
async fn an_event_that_corrects_the_records_says_so(pool: PgPool) {
    let v = Village::new(pool).await;
    let mut arrival = v.arrival(2, "2026-11-10").await;
    arrival["header"]["record_correction"] = true.into();
    let arrival = v.record("arrivals", &arrival).await;
    let tini = &arrival["people"][0]["id"];
    let family = json!({"id": arrival["families"][0]["family"]["id"]});
    let mut departure = v.departure(&family, "2026-11-12").await;
    departure["header"]["record_correction"] = true.into();
    let departure = v.record("departures", &departure).await;

    let path = format!("{RESIDENTS}/{}", tini.as_str().unwrap());
    let events = v.h.get(&path, &v.admin).await.body["events"].clone();
    let marks: Vec<&Value> = events
        .as_array()
        .unwrap()
        .iter()
        .map(|event| &event["record_correction"])
        .collect();
    assert_eq!(marks, [true, true]);
    let print = record_of(&v.h, &v.admin, tini).await;
    assert_eq!(
        events_on_paper(&text_of(&print)),
        [
            "10-11-2026 Kedatangan (koreksi pencatatan) Dari Dumai",
            "12-11-2026 Kepindahan (koreksi pencatatan) Ke Pekanbaru",
        ]
    );

    v.voided(&departure).await;
    let print = record_of(&v.h, &v.admin, tini).await;
    assert_eq!(
        events_on_paper(&text_of(&print))[1],
        "12-11-2026 Kepindahan (koreksi pencatatan, dibatalkan) Ke Pekanbaru"
    );
}
