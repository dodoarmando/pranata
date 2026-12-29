//! The months of the Monthly Recap (D-81, D-82): as the screens read them, and
//! closed, reopened and sent.

mod common;
mod population_harness;

use std::time::Instant;

use axum::http::{StatusCode, header};
use population_harness::{
    BASELINE, Reply, assert_problem,
    locked::{
        AUDIT_LOG, MONTHS, NEVER, Village, assert_error, corrected, founding, moving, person, row,
    },
    prints, text_of,
};
use pranata::access::Permission;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::datetime;
use uuid::Uuid;

/// Everything that can be done with a month.
const ACTIONS: [&str; 3] = ["close", "reopen", "send"];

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
    let sent = v.sending("2026-11", "2026-12-05").await;
    v.done("2026-11", "send", sent).await;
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
    assert_eq!(now[2]["sent_on"], "2026-12-05");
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
    let sent = v.sending("2026-11", "2026-12-07").await;
    let reply = v.ask("2026-11", "send", sent).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT);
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

/// What to send with each action so that only the month can be in the way.
fn body(v: &Village, action: &str) -> Value {
    match action {
        "send" => json!({"sent_on": v.today().to_string(), "closed_at": NEVER}),
        _ => json!({}),
    }
}

/// Ask for everything that the list does not offer. Each is refused and changes
/// nothing.
async fn only_what_is_offered(v: &Village) {
    for line in list(v).await {
        let month = &line["month"].as_str().unwrap()[..7];
        for action in ACTIONS {
            if line["can"].as_array().unwrap().contains(&action.into()) {
                continue;
            }
            let before = v.digests().await;
            let reply = v.ask(month, action, body(v, action)).await;
            assert_eq!(reply.status, StatusCode::CONFLICT, "{action} {month}");
            assert_eq!(v.digests().await, before, "{action} {month}");
        }
    }
}

async fn refused(v: &Village, month: &str, action: &str, code: &str) {
    let reply = v.ask(month, action, body(v, action)).await;
    assert_problem(&reply, StatusCode::CONFLICT, code);
}

/// The first two months of a Village, from the lock to the second report. This is
/// what R2-C is for.
#[sqlx::test]
async fn two_months_in_a_row(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let undo = format!("{BASELINE}/undo");
    let undone = v.h.post(&undo, &v.admin, json!({})).await;
    assert_eq!(undone.status, StatusCode::NO_CONTENT, "{}", undone.body);
    v.later(datetime!(2026-12-20 03:00 UTC)).await;
    let first = json!({"first_month": "2026-12-01"});
    let locked = v.h.post(BASELINE, &v.admin, first).await;
    assert_eq!(locked.status, StatusCode::NO_CONTENT, "{}", locked.body);

    v.record("births", &v.birth("2026-12-05").await).await;
    v.record("arrivals", &v.arrival(2, "2026-12-08").await)
        .await;
    let to = v.h.rt(1, 1).await;
    let form = moving(&v, &[&v.alone["id"]], to, "2026-12-12").await;
    v.record("moves", &form).await;
    v.later(datetime!(2027-01-04 03:00 UTC)).await;
    v.done("2026-12", "close", json!({})).await;
    let sent = v.sending("2026-12", "2027-01-04").await;
    v.done("2026-12", "send", sent).await;
    let december = month(&v, "2026-12").await;
    assert_eq!(december["line"]["state"], "sent");
    assert_eq!(people(&december["total"]["closing"]["people"]), 6);
    assert_eq!(december["total"]["closing"]["families"], 3);

    // Kartini died in December, which nobody told until now.
    v.record("deaths", &v.death(&v.alone, 0, "2026-12-28").await)
        .await;
    v.record("deaths", &v.death(&v.couple, 2, "2027-01-02").await)
        .await;
    v.later(datetime!(2027-02-03 03:00 UTC)).await;
    v.done("2027-01", "close", json!({})).await;
    let sent = v.sending("2027-01", "2027-02-03").await;
    v.done("2027-01", "send", sent).await;

    assert_eq!(month(&v, "2026-12").await, december);
    let january = month(&v, "2027-01").await;
    assert_eq!(january["total"]["opening"], december["total"]["closing"]);
    for hamlet in [0, 1] {
        assert_eq!(
            december["rows"][hamlet]["counts"]["closing"],
            january["rows"][hamlet]["counts"]["opening"]
        );
    }
    assert_eq!(people(&january["total"]["died"]), 2);
    assert_eq!(people(&january["total"]["closing"]["people"]), 4);
    assert_eq!(
        january["rows"][0]["notes"],
        json!(["1 kematian tanggal 28-12-2026 baru dicatat"])
    );
    assert_eq!(v.rows().await, [row("2027-02 Mawar", [4, 0, 0, 0, 0, 4])]);
    assert_eq!(
        lines(&list(&v).await),
        [
            ("2027-02-01", "open", false, vec![]),
            ("2027-01-01", "sent", true, vec![]),
            ("2026-12-01", "sent", true, vec![]),
        ]
    );
}

#[sqlx::test]
async fn a_month_closes_in_order(pool: PgPool) {
    let mut v = Village::new(pool).await;
    // 23:30 on the last day in the Village, and 00:30 on the next.
    v.later(datetime!(2026-11-30 16:30 UTC)).await;
    refused(&v, "2026-11", "close", "month_not_ended").await;
    only_what_is_offered(&v).await;
    v.later(datetime!(2026-11-30 17:30 UTC)).await;
    refused(&v, "2026-12", "close", "month_not_ended").await;
    refused(&v, "2026-11", "reopen", "month_not_closed").await;
    refused(&v, "2026-11", "send", "month_not_closed").await;
    v.done("2026-11", "close", json!({})).await;

    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    refused(&v, "2026-11", "close", "month_changed").await;
    refused(&v, "2026-12", "close", "earlier_month_not_sent").await;
    only_what_is_offered(&v).await;
    // Reopened, November is an open month before December.
    v.done("2026-11", "reopen", json!({})).await;
    refused(&v, "2026-12", "close", "earlier_month_not_sent").await;
    only_what_is_offered(&v).await;
    v.done("2026-11", "close", json!({})).await;
    let sent = v.sending("2026-11", "2026-12-01").await;
    v.done("2026-11", "send", sent).await;
    for action in ACTIONS {
        refused(&v, "2026-11", action, "month_sent").await;
    }
    only_what_is_offered(&v).await;
    v.done("2026-12", "close", json!({})).await;

    for absent in ["2026-10", "2027-02", "2026-13", "januari"] {
        for action in ACTIONS {
            let reply = v.ask(absent, action, body(&v, action)).await;
            assert_problem(&reply, StatusCode::NOT_FOUND, "month_not_found");
        }
    }
}

#[sqlx::test]
async fn before_the_lock_no_month_is_closed(pool: PgPool) {
    let h = population_harness::Harness::new(pool).await;
    let admin = h.admin().await;
    for (action, body) in [
        ("close", json!({})),
        ("reopen", json!({})),
        ("send", json!({"sent_on": "2026-11-25", "closed_at": NEVER})),
    ] {
        let path = format!("{MONTHS}/2026-11/{action}");
        let reply = h.post(&path, &admin, body).await;
        assert_problem(&reply, StatusCode::CONFLICT, "population_not_locked");
    }
}

/// November counts a birth, a death, an arrival and a move, and the void of
/// nothing yet; December counts the void of the birth. It is 5 January.
async fn two_months_that_count(pool: PgPool) -> Village {
    let mut v = Village::new(pool).await;
    let birth = v.record("births", &v.birth("2026-11-05").await).await;
    v.record("deaths", &v.death(&v.alone, 0, "2026-11-15").await)
        .await;
    v.record("arrivals", &v.arrival(2, "2026-11-16").await)
        .await;
    v.later(datetime!(2026-12-10 03:00 UTC)).await;
    v.done("2026-11", "close", json!({})).await;
    let sent = v.sending("2026-11", "2026-12-10").await;
    v.done("2026-11", "send", sent).await;
    v.voided(&birth).await;
    let to = v.h.rt(2, 1).await;
    let form = moving(&v, &[&v.couple["id"]], to, "2026-12-08").await;
    v.record("moves", &form).await;
    v.later(datetime!(2027-01-05 03:00 UTC)).await;
    v
}

#[sqlx::test]
async fn reopening_leaves_no_trace(pool: PgPool) {
    let v = two_months_that_count(pool).await;
    let without_log = async || {
        let mut digests = v.digests().await;
        digests.remove(AUDIT_LOG).unwrap();
        digests
    };
    let (open, tables) = (month(&v, "2026-12").await, without_log().await);
    v.done("2026-12", "close", json!({})).await;
    for (table, expected) in [
        (
            "SELECT count(*) FROM recap_people WHERE month = '2026-12-01'",
            4,
        ),
        (
            "SELECT count(*) FROM recap_prints WHERE month = '2026-12-01'",
            2,
        ),
        (
            "SELECT count(*) FROM recap_months
             WHERE month = '2026-12-01' AND recap IS NOT NULL AND figures ->> 'people' = '4'",
            1,
        ),
        (
            "SELECT count(*) FROM population_changes WHERE counted_in = '2026-12-01'",
            1,
        ),
        (
            "SELECT count(*) FROM population_changes WHERE void_counted_in = '2026-12-01'",
            1,
        ),
    ] {
        assert_eq!(v.count(table).await, expected, "{table}");
    }

    v.done("2026-12", "reopen", json!({})).await;
    assert_eq!(month(&v, "2026-12").await, open);
    assert_eq!(without_log().await, tables);
    // It is an open month like any other: a mistake in it leaves no trace.
    let death = v
        .record("deaths", &v.death(&v.couple, 1, "2026-12-20").await)
        .await;
    v.voided(&death).await;
    v.done("2026-12", "close", json!({})).await;
    assert_eq!(month(&v, "2026-12").await["total"], open["total"]);
}

/// A month in which nothing happened is all that keeps the lock.
#[sqlx::test]
async fn the_lock_can_be_undone_after_a_reopening(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    let undo = format!("{BASELINE}/undo");
    v.done("2026-11", "close", json!({})).await;
    let reply = v.h.post(&undo, &v.admin, json!({})).await;
    assert_problem(&reply, StatusCode::CONFLICT, "baseline_in_use");
    v.done("2026-11", "reopen", json!({})).await;
    let reply = v.h.post(&undo, &v.admin, json!({})).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

/// An Official who signs, with a Tenure in the Position.
async fn official(v: &Village, name: &str, position: &str) -> Uuid {
    sqlx::query(
        "INSERT INTO positions (kind, name, position) SELECT 'other', $1, 5
         WHERE NOT EXISTS (SELECT 1 FROM positions WHERE name = $1)",
    )
    .bind(position)
    .execute(&v.h.pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "WITH official AS (INSERT INTO officials (name) VALUES ($1) RETURNING id)
         INSERT INTO tenures (position_id, official_id, kind, starts_on)
         SELECT p.id, official.id, 'definitive', '2026-01-01'
         FROM positions p, official WHERE p.name = $2
         RETURNING id",
    )
    .bind(name)
    .bind(position)
    .fetch_one(&v.h.pool)
    .await
    .unwrap()
}

#[sqlx::test]
async fn a_stored_print_stays(pool: PgPool) {
    let mut v = Village::new(pool).await;
    official(&v, "Bambang Contoh", "Sekretaris Desa").await;
    let deputy = official(&v, "Dewi Contoh", "Kepala Urusan Umum").await;
    let birth = v.record("births", &v.birth("2026-11-05").await).await;
    let death = v
        .record("deaths", &v.death(&v.alone, 0, "2026-11-15").await)
        .await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    let print = async |book: &str, body: Value| {
        let path = format!("{MONTHS}/2026-11/{book}/print");
        v.h.post(&path, &v.admin, body).await
    };
    let signed = json!({"village_head": deputy, "paper": "a4"});
    v.done("2026-11", "close", signed).await;
    let books = ["recap", "mutations"];
    let mut stored = Vec::new();
    for book in books {
        let reply = print(book, json!({})).await;
        let text = text_of(&reply);
        assert!(!text.contains("KONSEP"), "{text}");
        for name in ["Dewi Contoh", "Bambang Contoh", "5 Desember 2026"] {
            assert!(text.contains(name), "{name} is missing: {text}");
        }
        assert_eq!(text.contains("Sari"), book == "mutations", "{text}");
        assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
        stored.push(reply.bytes);
    }

    v.voided(&death).await;
    for statement in [
        "UPDATE village SET name = 'Lain Sama Sekali'",
        "UPDATE region_units SET name = 'Teratai' WHERE name = 'Mawar'",
        "UPDATE residents SET name = 'Orang Lain' WHERE name = 'Sari'",
        "UPDATE officials SET name = 'Bukan Dewi' WHERE name = 'Dewi Contoh'",
        "UPDATE tenures SET ends_on = '2026-12-01'",
    ] {
        v.run(statement).await;
    }
    let sent = v.sending("2026-11", "2026-12-05").await;
    v.done("2026-11", "send", sent).await;
    // Nor does it matter who should sign now, and on what paper.
    let other = json!({"village_head": deputy, "secretary": deputy, "paper": "f4"});
    for (book, stored) in books.into_iter().zip(&stored) {
        for body in [json!({}), other.clone()] {
            let reply = print(book, body).await;
            assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
            assert!(reply.bytes == *stored, "{book} is another PDF");
        }
    }

    let mut named: Vec<Uuid> = [&birth["people"][0]["id"], &v.alone["members"][0]["id"]]
        .map(|id| id.as_str().unwrap().parse().unwrap())
        .to_vec();
    named.sort_unstable();
    let entries = prints(&v.h).await;
    assert_eq!(entries.len(), 6);
    for (kind, _, changes, residents) in entries {
        if kind == "mutation_register" {
            assert_eq!(residents, named);
        } else {
            assert_eq!((kind.as_str(), residents), ("monthly_recap", vec![]));
        }
        assert_eq!(changes[0]["after"], "2026-11-01");
    }
}

/// Run a statement as the application's role; the SQLSTATE when it is refused.
async fn as_app(v: &Village, sql: &'static str) -> Option<String> {
    let mut tx = v.h.pool.begin().await.unwrap();
    sqlx::query("SET LOCAL ROLE pranata_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    let error = sqlx::query(sql).execute(&mut *tx).await.err()?;
    let code = error.as_database_error().unwrap().code().unwrap();
    Some(code.into_owned())
}

#[sqlx::test]
async fn sent_is_final(pool: PgPool) {
    let v = two_months_that_count(pool).await;
    refused(&v, "2026-11", "reopen", "month_sent").await;
    refused(&v, "2026-11", "send", "month_sent").await;
    for statement in [
        "UPDATE recap_months SET sent_note = 'Lain' WHERE state = 'sent'",
        "UPDATE recap_months SET recap = '{}' WHERE state = 'sent'",
        "UPDATE recap_months SET state = 'closed' WHERE state = 'sent'",
        "DELETE FROM recap_months WHERE state = 'sent'",
        "UPDATE recap_people SET sex = 'male' WHERE month = '2026-11-01'",
        "DELETE FROM recap_people WHERE month = '2026-11-01'",
        "UPDATE recap_prints SET pdf = ''",
        "DELETE FROM recap_prints",
        // Nor what it counted: the birth, the death and the arrival. The move and
        // the void of the birth are for December.
        "UPDATE population_changes SET counted_in = NULL WHERE counted_in = '2026-11-01'",
        "UPDATE population_changes SET counted_in = '2026-12-01' WHERE counted_in = '2026-11-01'",
        "UPDATE population_changes SET counted_in = '2026-11-01' WHERE kind = 'move'",
        "UPDATE population_changes SET void_counted_in = '2026-11-01' WHERE kind = 'birth'",
    ] {
        let refused = as_app(&v, statement).await;
        assert_eq!(refused.as_deref(), Some("23001"), "{statement}");
    }

    v.done("2026-12", "close", json!({})).await;
    let forget = "UPDATE population_changes SET void_counted_in = NULL WHERE kind = 'birth'";
    // Reopening does that.
    assert_eq!(as_app(&v, forget).await, None);
    let sent = v.sending("2026-12", "2027-01-05").await;
    v.done("2026-12", "send", sent).await;
    assert_eq!(as_app(&v, forget).await.as_deref(), Some("23001"));
}

#[sqlx::test]
async fn sending_tells_when_and_how(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    v.done("2026-11", "close", json!({})).await;
    let before = v.digests().await;
    // The last day of the month is not after it.
    for sent_on in ["2026-11-30", "2026-12-06"] {
        let body = v.sending("2026-11", sent_on).await;
        let reply = v.ask("2026-11", "send", body).await;
        assert_problem(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "sent_date_invalid",
        );
    }
    for (note, code) in [
        ("NIK 9999990101900001".to_owned(), "number_in_text"),
        ("a".repeat(501), "text_too_long"),
    ] {
        let mut body = v.sending("2026-11", "2026-12-01").await;
        body["note"] = note.into();
        assert_error(&v.ask("2026-11", "send", body).await, "note", code);
    }
    assert_eq!(v.digests().await, before);

    let mut body = v.sending("2026-11", "2026-12-01").await;
    body["note"] = " Diantar Pak Bambang ".into();
    v.done("2026-11", "send", body).await;
    let sent = month(&v, "2026-11").await;
    assert_eq!(sent["line"]["sent_on"], "2026-12-01");
    assert_eq!(sent["sent_note"], "Diantar Pak Bambang");
    let by = v.count(
        "SELECT count(*) FROM recap_months WHERE sent_by IS NOT NULL AND sent_at IS NOT NULL",
    );
    assert_eq!(by.await, 1);
}

/// Sending is final, so it is only for the month that the User looked at. One that
/// was reopened and closed again has the same figures, but maybe other signers.
#[sqlx::test]
async fn a_month_that_was_closed_again_is_not_sent_unseen(pool: PgPool) {
    let mut v = Village::new(pool).await;
    assert_eq!(month(&v, "2026-11").await["closed_at"], Value::Null);
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    v.done("2026-11", "close", json!({})).await;
    let seen = month(&v, "2026-11").await;
    assert_eq!(seen["closed_at"], "2026-12-05T03:00:00Z");
    let old = v.sending("2026-11", "2026-12-05").await;

    v.done("2026-11", "reopen", json!({})).await;
    refused(&v, "2026-11", "send", "month_not_closed").await;
    v.later(datetime!(2026-12-05 03:00:00.000_001 UTC)).await;
    v.done("2026-11", "close", json!({})).await;
    let again = month(&v, "2026-11").await;
    assert_eq!(again["total"], seen["total"]);

    let before = v.digests().await;
    let reply = v.ask("2026-11", "send", old.clone()).await;
    assert_problem(&reply, StatusCode::CONFLICT, "month_changed");
    assert_eq!(v.digests().await, before);
    // Without the stamp nothing tells what the User saw.
    let reply = v.ask("2026-11", "send", json!({"sent_on": "2026-12-05"}));
    assert!(reply.await.status.is_client_error());
    assert_eq!(v.digests().await, before);

    let sent = v.sending("2026-11", "2026-12-05").await;
    v.done("2026-11", "send", sent).await;
    let sent = month(&v, "2026-11").await;
    assert_eq!(sent["closed_at"], again["closed_at"]);
    // Sent is told before anything else.
    let reply = v.ask("2026-11", "send", old).await;
    assert_problem(&reply, StatusCode::CONFLICT, "month_sent");
}

/// Each step leaves one entry that names the month, nobody and no note.
#[sqlx::test]
async fn each_step_leaves_an_entry(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    for action in ["close", "reopen", "close"] {
        v.done("2026-11", action, json!({})).await;
    }
    let mut sent = v.sending("2026-11", "2026-12-05").await;
    sent["note"] = "Diantar Bambang".into();
    v.done("2026-11", "send", sent).await;
    let entries: Vec<(String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT object_id, summary, changes, resident_ids FROM audit_entries
         WHERE object_type = 'recap_month' AND action = 'update' ORDER BY id",
    )
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let of = |field: &str, before: Value, after: &str| json!({"field": field, "before": before, "after": after});
    let november = of("month", Value::Null, "2026-11-01");
    let closed = json!([november, of("state", "open".into(), "closed")]);
    let reopened = json!([november, of("state", "closed".into(), "open")]);
    let sent = json!([
        november,
        of("state", "closed".into(), "sent"),
        of("sent_on", Value::Null, "2026-12-05"),
    ]);
    let expected = [
        ("Closed a month", closed.clone()),
        ("Reopened a month", reopened),
        ("Closed a month", closed),
        ("Marked a month as sent", sent),
    ]
    .map(|(summary, changes)| ("2026-11".to_owned(), summary.to_owned(), changes, vec![]));
    assert_eq!(entries, expected);
}

/// Someone who may write closes and reopens; Sent needs Sudo Mode as well.
#[sqlx::test]
async fn only_sent_needs_sudo(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    v.h.clock.advance(time::Duration::hours(1));
    let sent = json!({"sent_on": "2026-12-05", "closed_at": NEVER});
    let reply = v.ask("2026-11", "send", sent).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");
    for action in ["close", "reopen", "close"] {
        v.done("2026-11", action, json!({})).await;
    }
}

/// Both run at once, the death a little later each time, so that it falls before,
/// into and after the closing. One month counts it, whatever happens. Which comes
/// first is chance there, so two more rounds have the one wait for the other.
#[sqlx::test]
async fn a_death_while_the_month_is_closed(pool: PgPool) {
    const TIMED: u32 = 20;
    let mut v = Village::new(pool.clone()).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    let started = Instant::now();
    v.done("2026-11", "close", json!({})).await;
    let takes = started.elapsed();
    v.done("2026-11", "reopen", json!({})).await;

    // How often the death came first, and how often the closing.
    let (mut death_first, mut closing_first) = (0, 0);
    for round in 0..TIMED + 2 {
        let death = v.death(&v.alone, 0, "2026-11-20").await;
        let close = v.ask("2026-11", "close", json!({}));
        let die = v.send("deaths", &death);
        let (closed, died) = if round < TIMED {
            tokio::join!(close, async {
                tokio::time::sleep(takes * round / 15).await;
                die.await
            })
        } else {
            // Whoever waits for the lock first gets it first.
            let mut held = pool.begin().await.unwrap();
            sqlx::query("SELECT 1 FROM population_state FOR UPDATE")
                .execute(&mut *held)
                .await
                .unwrap();
            let release = async {
                common::wait_for_lock_waits(&pool, 2).await;
                held.commit().await.unwrap();
            };
            let (closed, died, ()) = if round == TIMED {
                let die = async {
                    common::wait_for_a_lock_wait(&pool).await;
                    die.await
                };
                tokio::join!(close, die, release)
            } else {
                let close = async {
                    common::wait_for_a_lock_wait(&pool).await;
                    close.await
                };
                tokio::join!(close, die, release)
            };
            (closed, died)
        };
        assert_eq!(died.status, StatusCode::CREATED, "{}", died.body);
        v.agrees().await;
        let counted = async |of: &str| people(&month(&v, of).await["total"]["died"]);
        let deaths = [counted("2026-11").await, counted("2026-12").await];
        if closed.status == StatusCode::NO_CONTENT {
            // The death is late if the closing came first.
            assert_eq!(deaths.iter().sum::<i64>(), 1, "round {round}: {deaths:?}");
            // The paper to sign says the same as the stored figures.
            let path = format!("{MONTHS}/2026-11/mutations/print");
            let register = text_of(&v.h.post(&path, &v.admin, json!({})).await);
            let listed = register.contains("Kartini");
            assert_eq!(listed, deaths[0] == 1, "round {round}: {register}");
            v.done("2026-11", "reopen", json!({})).await;
        } else {
            assert_problem(&closed, StatusCode::CONFLICT, "month_changed");
            assert_eq!(deaths, [1, 0], "round {round}");
        }
        if deaths[0] == 1 {
            death_first += 1;
        } else {
            closing_first += 1;
        }
        // Everything is open, so this leaves no trace.
        v.voided(&died.body).await;
    }
    println!("the death came first {death_first} times, the closing {closing_first} times");
    assert!(death_first > 0 && closing_first > 0);
}

#[sqlx::test]
async fn a_month_is_closed_once(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    let (one, two) = tokio::join!(
        v.ask("2026-11", "close", json!({})),
        v.ask("2026-11", "close", json!({}))
    );
    let (done, refused) = if one.status == StatusCode::NO_CONTENT {
        (one, two)
    } else {
        (two, one)
    };
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.body);
    assert_problem(&refused, StatusCode::CONFLICT, "month_changed");
    v.agrees().await;
}

/// While its books are laid out nobody waits for the closing, so what they say can
/// change. Then nothing is stored; a signer who stopped is no reason for that.
#[sqlx::test]
async fn what_changed_while_the_books_were_laid_out(pool: PgPool) {
    let mut v = Village::new(pool.clone()).await;
    let head = official(&v, "Bambang Contoh", "Kepala Urusan Umum").await;
    v.record("births", &v.birth("2026-11-05").await).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    for (statement, code) in [
        // A name in the Mutation Register, and one in the recap.
        (
            "UPDATE residents SET name = 'Sri' WHERE name = 'Sari'",
            Some("month_changed"),
        ),
        (
            "UPDATE region_units SET name = 'Teratai' WHERE name = 'Mawar'",
            Some("month_changed"),
        ),
        ("UPDATE tenures SET ends_on = '2026-12-01'", None),
    ] {
        let mut held = pool.begin().await.unwrap();
        sqlx::query("SELECT 1 FROM population_state FOR UPDATE")
            .execute(&mut *held)
            .await
            .unwrap();
        let close = v.ask("2026-11", "close", json!({"village_head": head}));
        let (reply, ()) = tokio::join!(close, async {
            // The books are there, and the closing waits for the lock.
            common::wait_for_a_lock_wait(&pool).await;
            sqlx::query(statement).execute(&mut *held).await.unwrap();
            held.commit().await.unwrap();
        });
        match code {
            Some(code) => {
                assert_problem(&reply, StatusCode::CONFLICT, code);
                let stored = "SELECT count(*) FROM recap_months WHERE state <> 'baseline'";
                assert_eq!(v.count(stored).await, 0, "{statement}");
            }
            None => assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body),
        }
    }
    let reply = v.ask("2026-11", "reopen", json!({})).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    // From the start such a signer is refused.
    let reply = v
        .ask("2026-11", "close", json!({"village_head": head}))
        .await;
    assert_problem(&reply, StatusCode::UNPROCESSABLE_ENTITY, "signer_inactive");
}

#[sqlx::test]
async fn figures_match_the_closing(pool: PgPool) {
    let mut v = Village::new(pool).await;
    // Turns 5 on the last day of November, and 15 on the first of December.
    let mut form = v.arrival(2, "2026-11-10").await;
    let members = [
        ("Tini", "head", "1990-08-17"),
        ("Ani", "child", "2021-11-30"),
        ("Ina", "child", "2011-12-01"),
    ];
    form["family"]["new"]["members"] = members
        .map(|(name, relationship, born)| {
            let mut member = person(name, relationship);
            member["birth_date"] = born.into();
            member
        })
        .to_vec()
        .into();
    v.record("arrivals", &form).await;
    v.run("UPDATE residents SET education = 'sd' WHERE name = 'Kartini'")
        .await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    // Both are gone by now, and Budi lives elsewhere, but not yet in November.
    v.record("deaths", &v.death(&v.alone, 0, "2026-12-02").await)
        .await;
    let budi = &v.couple["members"][2]["id"];
    let to = v.h.rt(2, 1).await;
    let form = founding(&v, &[&v.couple["id"]], &[(budi, "head")], to, "2026-12-02").await;
    v.record("regroups", &form).await;
    // Recorded on the day of the closing.
    v.run("UPDATE residents SET education = 'smp' WHERE name = 'Kartini'")
        .await;
    v.done("2026-11", "close", json!({})).await;

    let figures: Value =
        sqlx::query_scalar("SELECT figures FROM recap_months WHERE state = 'closed'")
            .fetch_one(&v.h.pool)
            .await
            .unwrap();
    let november = month(&v, "2026-11").await;
    let closing = &november["total"]["closing"];
    assert_eq!(figures["people"], people(&closing["people"]));
    assert_eq!(figures["people"], 7);
    assert_eq!(figures["families"], closing["families"]);
    assert_eq!(figures["families"], 3);
    assert_eq!(figures["as_of"], "2026-11-30");
    let of = |four: &Value, one: &str| four[format!("wni_{one}")].as_i64().unwrap();
    assert_eq!(figures["male"], of(&closing["people"], "l"));
    assert_eq!(figures["female"], of(&closing["people"], "p"));
    for (hamlet, row) in [0, 1].map(|n| (&figures["hamlets"][n], &november["rows"][n])) {
        let closing = &row["counts"]["closing"];
        assert_eq!(hamlet["name"], row["name"]);
        assert_eq!(hamlet["people"], people(&closing["people"]));
        assert_eq!(hamlet["families"], closing["families"]);
    }
    // Ani is 5, Ina still 14; the others are grown up.
    assert_eq!(figures["ages"], json!([0, 2, 0, 5, 0]));
    assert_eq!(figures["education"]["smp"], 1);
    assert_eq!(figures["education"]["sd"], Value::Null);
}

/// Hamlets are renamed without the lock, so one can get another name after the
/// closing compared what it is about to store. The month still has one name for it.
#[sqlx::test]
async fn a_stored_month_calls_a_hamlet_by_one_name(pool: PgPool) {
    let mut v = Village::new(pool.clone()).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    // The first query that stands for that moment: the last look at the names
    // before the month is stored, in the one transaction that writes. It reads the
    // old name, and every query after it the new one.
    sqlx::raw_sql(
        "ALTER TABLE village RENAME hamlet_term TO real_term;
         ALTER TABLE village RENAME TO real_village;
         CREATE FUNCTION rename_a_hamlet(term text) RETURNS text LANGUAGE plpgsql AS $$
         BEGIN
             IF current_setting('transaction_read_only') = 'off'
                 AND current_query() LIKE '%h.is_active, v.hamlet_term%'
             THEN
                 UPDATE region_units SET name = 'Teratai' WHERE name = 'Mawar';
             END IF;
             RETURN term;
         END
         $$;
         CREATE VIEW village AS
             SELECT v.*, rename_a_hamlet(real_term) AS hamlet_term FROM real_village v",
    )
    .execute(&pool)
    .await
    .unwrap();
    v.done("2026-11", "close", json!({})).await;

    let renamed = "SELECT count(*) FROM region_units WHERE name = 'Teratai'";
    assert_eq!(v.count(renamed).await, 1);
    let names: (Value, Value) = sqlx::query_as(
        "SELECT jsonb_path_query_array(recap, '$.rows[*].name'),
                jsonb_path_query_array(figures, '$.hamlets[*].name')
         FROM recap_months WHERE state = 'closed'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mawar = json!(["Mawar", "Melati"]);
    assert_eq!(names, (mawar.clone(), mawar));
}

/// A defect, which nothing in the API can make.
#[sqlx::test]
async fn closing_needs_a_balance(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    v.run("UPDATE residents SET state = 'left' WHERE name = 'Budi'")
        .await;
    assert_eq!(month(&v, "2026-12").await["difference"], 1);
    refused(&v, "2026-11", "close", "recap_does_not_add_up").await;
    only_what_is_offered(&v).await;
    v.run("UPDATE residents SET state = 'active' WHERE name = 'Budi'")
        .await;
    v.done("2026-11", "close", json!({})).await;
}
