//! The public figures (D-89): those of the lock at once, those of a month once
//! it is Sent, and the purge of the public cache where they change (D-12).

mod common;
mod population_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use population_harness::{
    BASELINE, Harness, Reply, Session, add, assert_problem, child, family,
    locked::{Village, corrected},
};
use pranata::config::ResidentData;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::datetime;
use tower::ServiceExt;

const PUBLIC: &str = "/api/public/population";
const UNDO: &str = "/api/admin/population/baseline/undo";

/// As a visitor asks, without a session.
async fn public(h: &Harness) -> Reply {
    h.request(Method::GET, PUBLIC, None, None).await
}

/// The answer, which must be there.
async fn shown(h: &Harness) -> Reply {
    let reply = public(h).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply
}

async fn hidden(h: &Harness) {
    assert_problem(
        &public(h).await,
        StatusCode::NOT_FOUND,
        "population_not_published",
    );
}

async fn lock(h: &Harness, admin: &Session, first_month: &str) -> Reply {
    h.post(BASELINE, admin, json!({"first_month": first_month}))
        .await
}

fn done(reply: &Reply) {
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

/// The purges that were queued, and how many of them still wait.
async fn purges(h: &Harness) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*), count(*) FILTER (WHERE done_at IS NULL)
         FROM jobs WHERE kind = 'purge_public_cache'",
    )
    .fetch_one(&h.pool)
    .await
    .unwrap()
}

/// The status and code of the answer where there is no Village.
async fn without_a_village(pool: PgPool) -> (StatusCode, Value) {
    let app = pranata::app(common::test_state(pool));
    let request = Request::get(PUBLIC).body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let problem: Value = serde_json::from_slice(&bytes).unwrap();
    (status, problem["code"].clone())
}

#[sqlx::test]
async fn nothing_before_the_lock(pool: PgPool) {
    assert_eq!(
        without_a_village(pool.clone()).await,
        (StatusCode::NOT_FOUND, json!("village_not_initialized"))
    );

    let h = Harness::new(pool).await;
    hidden(&h).await;
    h.save(&h.admin().await, &family(&h).await).await;
    hidden(&h).await;
}

#[sqlx::test]
async fn the_lock_shows_its_figures_at_once(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut five = family(&h).await;
    for name in ["Budi", "Joko", "Tono"] {
        add(&mut five, child(name));
    }
    h.save(&admin, &five).await;
    h.ready_to_lock().await;
    done(&lock(&h, &admin, "2026-11-01").await);

    let answer = shown(&h).await.body;

    assert_eq!(answer["as_of"], "2026-11-25");
    assert_eq!(answer["demo"], true);
    assert_eq!(answer["people"], json!({"kind": "exact", "count": 5}));
    assert_eq!(answer["families"], json!({"kind": "under_five"}));
}

#[sqlx::test]
async fn real_residents_are_not_called_invented(pool: PgPool) {
    let h = Harness::with_mode(pool, ResidentData::Real).await;
    let admin = h.admin().await;
    h.save(&admin, &family(&h).await).await;
    h.ready_to_lock().await;
    done(&lock(&h, &admin, "2026-11-01").await);

    assert_eq!(shown(&h).await.body["demo"], false);
}

#[sqlx::test]
async fn the_undo_takes_them_away(pool: PgPool) {
    let v = Village::new(pool).await;
    shown(&v.h).await;

    done(&v.h.post(UNDO, &v.admin, json!({})).await);

    hidden(&v.h).await;
}

/// Lock again, on 20 December, so that January 2027 is the first month, and go
/// to a day in February.
async fn january_is_over(v: &mut Village) {
    done(&v.h.post(UNDO, &v.admin, json!({})).await);
    v.later(datetime!(2026-12-20 03:00 UTC)).await;
    done(&lock(&v.h, &v.admin, "2027-01-01").await);
    v.later(datetime!(2027-02-05 03:00 UTC)).await;
}

#[sqlx::test]
async fn a_closed_month_waits_until_it_is_sent(pool: PgPool) {
    let mut v = Village::new(pool).await;
    january_is_over(&mut v).await;
    let baseline = shown(&v.h).await;
    assert_eq!(baseline.body["as_of"], "2026-12-20");

    v.done("2027-01", "close", json!({})).await;
    assert_eq!(shown(&v.h).await.bytes, baseline.bytes);

    let sent = v.sending("2027-01", "2027-02-05").await;
    v.done("2027-01", "send", sent).await;
    assert_eq!(shown(&v.h).await.body["as_of"], "2027-01-31");
}

#[sqlx::test]
async fn the_last_sent_month_stays_while_the_next_is_closed(pool: PgPool) {
    let mut v = Village::new(pool).await;
    january_is_over(&mut v).await;
    v.done("2027-01", "close", json!({})).await;
    let sent = v.sending("2027-01", "2027-02-05").await;
    v.done("2027-01", "send", sent).await;
    v.later(datetime!(2027-03-05 03:00 UTC)).await;
    let january = shown(&v.h).await;
    assert_eq!(january.body["as_of"], "2027-01-31");

    v.done("2027-02", "close", json!({})).await;
    assert_eq!(shown(&v.h).await.bytes, january.bytes);
    v.done("2027-02", "reopen", json!({})).await;
    assert_eq!(shown(&v.h).await.bytes, january.bytes);
}

#[sqlx::test]
async fn daily_edits_do_not_show(pool: PgPool) {
    let v = Village::new(pool).await;
    let locked = shown(&v.h).await;

    // Both would show: a fifth person, and the first recorded occupation.
    v.record("births", &v.birth("2026-11-24").await).await;
    corrected(&v, &v.couple["id"], |form| {
        form["members"][0]["occupation"] = 9.into();
    })
    .await;

    assert_eq!(shown(&v.h).await.bytes, locked.bytes);
}

#[sqlx::test]
async fn the_switch_and_the_kind_of_data_hide_them(pool: PgPool) {
    let v = Village::new(pool.clone()).await;
    shown(&v.h).await;

    for mode in [ResidentData::Off, ResidentData::Real] {
        hidden(&Harness::with_mode(pool.clone(), mode).await).await;
    }
}

#[sqlx::test]
async fn what_changes_the_public_figures_purges(pool: PgPool) {
    let mut v = Village::new(pool).await;
    // Done before the answer: no worker runs here.
    assert_eq!(purges(&v.h).await, (1, 0));
    let refused = lock(&v.h, &v.admin, "2026-11-01").await;
    assert_problem(&refused, StatusCode::CONFLICT, "population_locked");
    assert_eq!(purges(&v.h).await, (1, 0));
    done(&v.h.post(UNDO, &v.admin, json!({})).await);
    assert_eq!(purges(&v.h).await, (2, 0));
    v.run("DELETE FROM rt_checks").await;
    let refused = lock(&v.h, &v.admin, "2026-11-01").await;
    assert_problem(&refused, StatusCode::CONFLICT, "baseline_not_ready");
    assert_eq!(purges(&v.h).await, (2, 0));
    v.h.ready_to_lock().await;
    done(&lock(&v.h, &v.admin, "2026-11-01").await);
    assert_eq!(purges(&v.h).await, (3, 0));

    v.record("births", &v.birth("2026-11-24").await).await;
    v.later(datetime!(2026-12-05 03:00 UTC)).await;
    v.done("2026-11", "close", json!({})).await;
    v.done("2026-11", "reopen", json!({})).await;
    v.done("2026-11", "close", json!({})).await;
    assert_eq!(purges(&v.h).await, (3, 0));

    let sent = v.sending("2026-11", "2026-12-05").await;
    v.done("2026-11", "send", sent).await;
    assert_eq!(purges(&v.h).await, (4, 0));
}
