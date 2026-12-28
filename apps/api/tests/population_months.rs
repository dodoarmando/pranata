//! The months of the Monthly Recap (D-81, D-82) as the screens read them.

mod common;
mod population_harness;

use axum::http::{StatusCode, header};
use population_harness::{
    BASELINE, Reply, assert_problem,
    locked::{Village, corrected, founding, moving},
};
use pranata::access::Permission;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::datetime;

const MONTHS: &str = "/api/admin/population/months";

async fn get(v: &Village, month: &str) -> Reply {
    v.h.get(&format!("{MONTHS}/{month}"), &v.admin).await
}

/// A month that must be there.
async fn month(v: &Village, month: &str) -> Value {
    let reply = get(v, month).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

async fn list(v: &Village) -> Vec<Value> {
    let reply = v.h.get(MONTHS, &v.admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body.as_array().unwrap().clone()
}

/// The month, the state and what can be done, of each line.
fn lines(list: &[Value]) -> Vec<(&str, &str, bool, Vec<&str>)> {
    list.iter()
        .map(|line| {
            let can = line["can"].as_array().unwrap();
            (
                line["month"].as_str().unwrap(),
                line["state"].as_str().unwrap(),
                line["ended"].as_bool().unwrap(),
                can.iter().map(|action| action.as_str().unwrap()).collect(),
            )
        })
        .collect()
}

/// How many people a balance or a column counts.
fn people(four: &Value) -> i64 {
    let columns = four.as_object().unwrap().values();
    columns.map(|count| count.as_i64().unwrap()).sum()
}

/// The names of the rows, in their order.
fn hamlets(month: &Value) -> Vec<&str> {
    let rows = month["rows"].as_array().unwrap();
    rows.iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn before_the_lock_there_is_no_month(pool: PgPool) {
    let h = population_harness::Harness::new(pool).await;
    let admin = h.admin().await;
    let reply = h.get(MONTHS, &admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body, json!([]));
    let reply = h.get(&format!("{MONTHS}/2026-11"), &admin).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "month_not_found");
}

#[sqlx::test]
async fn the_months_since_the_lock_are_listed(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let now = list(&v).await;
    assert_eq!(lines(&now), [("2026-11-01", "open", false, vec![])]);
    assert_eq!(people(&now[0]["closing"]["people"]), 4);
    assert_eq!(now[0]["closing"]["families"], 2);
    assert_eq!(now[0]["sent_on"], Value::Null);

    // Half an hour before the month is over in the Village, and half an hour
    // after.
    v.later(datetime!(2026-11-30 16:30 UTC)).await;
    assert_eq!(
        lines(&list(&v).await),
        [("2026-11-01", "open", false, vec![])]
    );
    v.later(datetime!(2026-11-30 17:30 UTC)).await;
    assert_eq!(
        lines(&list(&v).await),
        [
            ("2026-12-01", "open", false, vec![]),
            ("2026-11-01", "open", true, vec!["close"]),
        ]
    );
    // The turn of the year; only the first open month can be closed.
    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    assert_eq!(
        lines(&list(&v).await),
        [
            ("2027-01-01", "open", false, vec![]),
            ("2026-12-01", "open", true, vec![]),
            ("2026-11-01", "open", true, vec!["close"]),
        ]
    );
}

#[sqlx::test]
async fn a_month_is_there_from_the_first_to_the_current_one(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    for there in ["2026-11", "2026-12"] {
        assert_eq!(
            month(&v, there).await["line"]["month"],
            format!("{there}-01")
        );
    }
    for absent in [
        "2026-10",
        "2027-01",
        "2025-12",
        "2026-13",
        "2026-00",
        "2026-11-01",
        "2026-1",
        "26-11",
        "%2B026-11",
        "2026%2F11",
        "november",
        "00000000-0000-0000-0000-000000000000",
    ] {
        let reply = get(&v, absent).await;
        assert_problem(&reply, StatusCode::NOT_FOUND, "month_not_found");
        assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    }
}

/// The Baseline is locked for the month to come, and something happens before.
#[sqlx::test]
async fn a_first_month_that_has_not_begun_is_there_once_it_counts_something(pool: PgPool) {
    let v = Village::new(pool).await;
    let undo = format!("{BASELINE}/undo");
    let undone = v.h.post(&undo, &v.admin, json!({})).await;
    assert_eq!(undone.status, StatusCode::NO_CONTENT, "{}", undone.body);
    let lock = json!({"first_month": "2026-12-01"});
    let lock = v.h.post(BASELINE, &v.admin, lock).await;
    assert_eq!(lock.status, StatusCode::NO_CONTENT, "{}", lock.body);
    assert_eq!(list(&v).await, Vec::<Value>::new());
    let reply = get(&v, "2026-12").await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "month_not_found");

    v.record("births", &v.birth("2026-11-24").await).await;
    assert_eq!(
        lines(&list(&v).await),
        [("2026-12-01", "open", false, vec![])]
    );
    let december = month(&v, "2026-12").await;
    assert_eq!(people(&december["total"]["born"]), 1);
    assert_eq!(
        december["rows"][0]["notes"],
        json!(["1 kelahiran tanggal 24-11-2026 baru dicatat"])
    );
    let reply = get(&v, "2026-11").await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "month_not_found");
}

#[sqlx::test]
async fn a_month_counts_every_hamlet_and_names_nobody(pool: PgPool) {
    let v = Village::new(pool).await;
    v.record("births", &v.birth("2026-11-05").await).await;
    v.record("deaths", &v.death(&v.alone, 0, "2026-11-15").await)
        .await;
    let budi = &v.couple["members"][2]["id"];
    let rt = v.h.rt(2, 1).await;
    let form = founding(&v, &[&v.couple["id"]], &[(budi, "head")], rt, "2026-11-12").await;
    v.record("regroups", &form).await;

    let reply = get(&v, "2026-11").await;
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    let november = reply.body;
    let none = json!({"wna_l": 0, "wna_p": 0, "wni_l": 0, "wni_p": 0});
    let of = |l: i64, p: i64| json!({"wna_l": 0, "wna_p": 0, "wni_l": l, "wni_p": p});
    assert_eq!(hamlets(&november), ["Mawar", "Melati"]);
    assert_eq!(
        november["rows"][0]["counts"],
        json!({
            "opening": {"people": of(2, 1), "families": 1},
            "born": of(0, 1), "arrived": none, "died": none, "left": of(1, 0),
            "closing": {"people": of(1, 2), "families": 1},
        })
    );
    assert_eq!(
        november["rows"][0]["notes"],
        json!(["1 orang pindah ke Dusun Melati"])
    );
    assert_eq!(
        november["rows"][1]["counts"],
        json!({
            "opening": {"people": of(0, 1), "families": 1},
            "born": none, "arrived": of(1, 0), "died": of(0, 1), "left": none,
            "closing": {"people": of(1, 0), "families": 1},
        })
    );
    assert_eq!(
        november["total"],
        json!({
            "opening": {"people": of(2, 2), "families": 2},
            "born": of(0, 1), "arrived": of(1, 0), "died": of(0, 1), "left": of(1, 0),
            "closing": {"people": of(2, 2), "families": 2},
        })
    );
    assert_eq!(november["line"]["closing"], november["total"]["closing"]);
    assert_eq!(november["difference"], Value::Null);
    let text = november.to_string();
    for name in ["Sari", "Kartini", "Budi", "Sutrisno", "Wagiyem"] {
        assert!(!text.contains(name), "{name} is there: {text}");
    }
}

#[sqlx::test]
async fn a_hamlet_has_a_row_while_it_is_used_or_counted(pool: PgPool) {
    let v = Village::new(pool).await;
    // Nobody lives in either; one of them is closed.
    v.run(
        "INSERT INTO region_units (level, name, position, is_active)
         VALUES ('hamlet', 'Kenanga', 0, true), ('hamlet', 'Anggrek', 1, false)",
    )
    .await;
    let november = month(&v, "2026-11").await;
    assert_eq!(hamlets(&november), ["Kenanga", "Mawar", "Melati"]);
    let empty = &november["rows"][0];
    assert_eq!(people(&empty["counts"]["opening"]["people"]), 0);
    assert_eq!(people(&empty["counts"]["closing"]["people"]), 0);
    assert_eq!(empty["notes"], json!([]));

    // One that was closed has its row as long as it has figures.
    let rt = v.h.rt(1, 1).await;
    v.record(
        "moves",
        &moving(&v, &[&v.alone["id"]], rt, "2026-11-20").await,
    )
    .await;
    v.run("UPDATE region_units SET is_active = false WHERE name = 'Melati'")
        .await;
    let november = month(&v, "2026-11").await;
    assert_eq!(hamlets(&november), ["Kenanga", "Mawar", "Melati"]);
    assert_eq!(
        november["rows"][2]["notes"],
        json!(["1 orang pindah ke Dusun Mawar"])
    );
}

/// The recap and the Residents do not agree: a defect, which nothing in the API
/// can make.
#[sqlx::test]
async fn a_difference_is_shown_and_logged(pool: PgPool) {
    let logs = common::capture_logs();
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    assert_eq!(month(&v, "2026-12").await["difference"], Value::Null);
    let told = || logs.text().matches("the recap does not agree").count();
    assert_eq!(told(), 0);

    // Kartini is in the couple's Hamlet now; every sum still balances.
    v.run(
        "UPDATE residents SET family_id = (SELECT id FROM families WHERE card_number IS NOT NULL),
                              position = 9, relationship = 'relative'
         WHERE name = 'Kartini'",
    )
    .await;
    let december = month(&v, "2026-12").await;
    assert_eq!(december["difference"], 1);
    assert_eq!(told(), 1);
    // Only the newest month is compared, but the first cannot be closed either.
    assert_eq!(month(&v, "2026-11").await["difference"], Value::Null);
    assert_eq!(
        lines(&list(&v).await),
        [
            ("2026-12-01", "open", false, vec![]),
            ("2026-11-01", "open", true, vec![]),
        ]
    );

    v.run("UPDATE residents SET state = 'left' WHERE name IN ('Kartini', 'Budi')")
        .await;
    assert_eq!(month(&v, "2026-12").await["difference"], 2);
    let text = logs.text();
    for line in text
        .lines()
        .filter(|line| line.contains("the recap does not agree"))
    {
        assert!(line.contains("ERROR"), "{line}");
        for name in ["Kartini", "Budi", "Sutrisno"] {
            assert!(!line.contains(name), "{line}");
        }
    }
}

#[sqlx::test]
async fn a_stored_month_reads_as_it_was_stored(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.record("births", &v.birth("2026-11-05").await).await;
    let death = v
        .record("deaths", &v.death(&v.alone, 0, "2026-11-15").await)
        .await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    let open = month(&v, "2026-11").await;
    v.store_month().await;

    let stored = month(&v, "2026-11").await;
    assert_eq!(stored["line"]["state"], "closed");
    for part in ["rows", "total", "difference"] {
        assert_eq!(stored[part], open[part], "{part}");
    }
    assert_eq!(stored["line"]["closing"], open["line"]["closing"]);
    assert_eq!(
        lines(&list(&v).await),
        [
            ("2026-12-01", "open", false, vec![]),
            ("2026-11-01", "closed", true, vec!["reopen", "send"]),
        ]
    );

    // Nothing that happens later reaches it: another name of a Hamlet, another
    // word for them, another Hamlet, a correction and a void.
    for statement in [
        "UPDATE region_units SET name = 'Teratai' WHERE name = 'Mawar'",
        "UPDATE village SET hamlet_term = 'Lingkungan'",
        "INSERT INTO region_units (level, name, position) VALUES ('hamlet', 'Kenanga', 0)",
    ] {
        v.run(statement).await;
    }
    corrected(&v, &v.couple["id"], |form| {
        form["members"][0]["citizenship"] = "wna".into();
    })
    .await;
    v.voided(&death).await;
    assert_eq!(month(&v, "2026-11").await, stored);

    let december = month(&v, "2026-12").await;
    assert_eq!(hamlets(&december), ["Kenanga", "Teratai", "Melati"]);
    assert_eq!(december["total"]["opening"], stored["total"]["closing"]);
    assert_eq!(
        december["rows"][1]["notes"],
        json!(["Pembetulan kewarganegaraan 1 orang"])
    );
    assert_eq!(
        december["rows"][2]["notes"],
        json!(["Pembatalan 1 kematian tanggal 15-11-2026"])
    );

    // A Sent month has the day it was sent on, and lets the next one close.
    v.run("UPDATE recap_months SET state = 'sent', sent_on = '2026-12-07' WHERE state = 'closed'")
        .await;
    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    let now = list(&v).await;
    assert_eq!(
        lines(&now),
        [
            ("2027-01-01", "open", false, vec![]),
            ("2026-12-01", "open", true, vec!["close"]),
            ("2026-11-01", "sent", true, vec![]),
        ]
    );
    assert_eq!(now[2]["sent_on"], "2026-12-07");
}

/// The changes since then contradict each other: a defect, which nothing in the
/// API can make. What was reported can be read all the same.
#[sqlx::test]
async fn a_stored_month_is_read_though_the_open_ones_cannot_be_computed(pool: PgPool) {
    let logs = common::capture_logs();
    let mut v = Village::new(pool).await;
    v.record("births", &v.birth("2026-11-05").await).await;
    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    v.store_month().await;
    let print = async |month: &str, book: &str| {
        let path = format!("{MONTHS}/{month}/{book}/print");
        v.h.post(&path, &v.admin, json!({})).await
    };
    v.record("deaths", &v.death(&v.alone, 0, "2026-12-10").await)
        .await;
    let contradict = async || {
        v.run(
            "UPDATE population_change_residents SET family_before =
                 (SELECT id FROM families WHERE id <> family_before LIMIT 1)
             WHERE state_after = 'died'",
        )
        .await;
    };

    let closed = month(&v, "2026-11").await;
    let before = list(&v).await;
    contradict().await;
    assert_eq!(month(&v, "2026-11").await, closed);
    v.run("UPDATE recap_months SET state = 'sent', sent_on = '2026-12-07' WHERE state = 'closed'")
        .await;
    let sent = month(&v, "2026-11").await;
    assert_eq!(sent["line"]["state"], "sent");
    assert_eq!(sent["total"], closed["total"]);
    for book in ["recap", "mutations"] {
        assert_eq!(print("2026-11", book).await.status, StatusCode::OK);
    }

    // The first open month has no figures and cannot be closed, though it ended
    // and November is Sent.
    let told = || {
        logs.text()
            .matches("the open months cannot be computed")
            .count()
    };
    assert_eq!(told(), 0);
    let now = list(&v).await;
    assert_eq!(told(), 1);
    assert_eq!(
        lines(&now),
        [
            ("2026-12-01", "open", true, vec![]),
            ("2026-11-01", "sent", true, vec![]),
        ]
    );
    assert_eq!(now[0]["closing"], Value::Null);
    assert_eq!(now[1]["closing"], before[2]["closing"]);
    let text = logs.text();
    let error = text
        .lines()
        .find(|line| line.contains("the open months cannot be computed"));
    let error = error.unwrap();
    assert!(error.contains("ERROR"), "{error}");
    assert!(error.contains("does not find resident"), "{error}");
    assert!(!error.contains("Kartini"), "{error}");

    // There is nothing to show of an open month.
    for reply in [get(&v, "2026-12").await, print("2026-12", "recap").await] {
        assert_problem(&reply, StatusCode::INTERNAL_SERVER_ERROR, "internal_error");
    }
}

/// The stored recap holds names, and a complaint about JSON quotes it.
#[sqlx::test]
async fn a_stored_month_that_cannot_be_read_names_nobody_in_the_log(pool: PgPool) {
    let logs = common::capture_logs();
    let mut v = Village::new(pool).await;
    let mut birth = v.birth("2026-11-05").await;
    birth["child"]["name"] = "Rahasiawati".into();
    v.record("births", &birth).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    v.store_month().await;
    v.run("UPDATE recap_months SET recap = jsonb_set(recap, '{mutations}', recap #> '{mutations,0,name}')
           WHERE state = 'closed'")
        .await;
    let reply = get(&v, "2026-11").await;
    assert_problem(&reply, StatusCode::INTERNAL_SERVER_ERROR, "internal_error");
    let text = logs.text();
    assert!(!text.contains("Rahasiawati"));
    assert!(text.contains("the stored recap of 2026-11 cannot be read: Data"));
}

/// December waits until November is Sent.
#[sqlx::test]
async fn a_month_after_a_closed_one_cannot_be_closed_yet(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    v.store_month().await;
    assert_eq!(
        lines(&list(&v).await),
        [
            ("2027-01-01", "open", false, vec![]),
            ("2026-12-01", "open", true, vec![]),
            ("2026-11-01", "closed", true, vec!["reopen", "send"]),
        ]
    );
}

#[sqlx::test]
async fn a_reader_sees_the_months(pool: PgPool) {
    let v = Village::new(pool).await;
    let reader = v.h.session(&[Permission::ResidentRead]).await;
    for path in [MONTHS.to_owned(), format!("{MONTHS}/2026-11")] {
        assert_eq!(v.h.get(&path, &reader).await.status, StatusCode::OK);
    }
}
