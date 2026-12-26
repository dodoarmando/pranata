//! The prints about people (D-77, D-88).

mod common;
mod population_harness;

use axum::http::{StatusCode, header};
use common::{assert_golden, pdf_text};
use population_harness::{
    CARD, Harness, Reply, SUTRISNO, Session, WAGIYEM, add, assert_problem, child, family,
};
use serde_json::{Value, json};
use sqlx::PgPool;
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
