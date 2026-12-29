//! The lock of the Baseline and its undo (D-78), and what the database keeps
//! from then on (D-82, D-92).

mod common;
mod population_harness;

use axum::http::{Method, StatusCode};
use population_harness::{
    BASELINE, FAMILIES, Harness, Reply, Session, add, assert_problem, family,
};
use pranata::{
    access::Permission,
    config::ResidentData,
    population::{
        access::Mode,
        state::{begin_any, begin_locked, begin_write, mark_changed},
    },
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

const CHECK: &str = "/api/admin/population/baseline/check";
const UNDO: &str = "/api/admin/population/baseline/undo";
const STATUS: &str = "/api/admin/population/status";
const ME: &str = "/api/auth/me";

/// The example Family with everything the lock asks for.
async fn complete(h: &Harness) -> Value {
    let mut family = family(h).await;
    for member in family["members"].as_array_mut().unwrap() {
        member["citizenship"] = "wni".into();
    }
    family
}

async fn tick(h: &Harness, session: &Session, rt: Uuid) {
    let path = format!("/api/admin/population/rts/{rt}/check");
    let reply = h.put(&path, session, json!({"checked": true})).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

/// The example Family, complete, at an RT that is ticked.
async fn ready(h: &Harness, session: &Session) -> Value {
    let saved = h.save(session, &complete(h).await).await;
    tick(h, session, h.rt(1, 3).await).await;
    saved
}

async fn lock(h: &Harness, session: &Session) -> Reply {
    h.post(BASELINE, session, json!({"first_month": "2026-11-01"}))
        .await
}

async fn locked(h: &Harness, session: &Session) {
    let reply = lock(h, session).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

async fn check(h: &Harness, session: &Session) -> Value {
    let reply = h.get(CHECK, session).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

/// Runtime SQL, as everything these tests do beside the API.
async fn run(pool: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(pool).await.unwrap();
}

async fn count(pool: &PgPool, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// What stands in the lines of a problem list: its kind, RT, Family and count.
fn lines(problems: &Value) -> Vec<(&str, Option<i64>, Option<&str>, i64)> {
    problems
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            (
                problem["kind"].as_str().unwrap(),
                problem["place"]["rt"].as_i64(),
                problem["family"]["id"].as_str(),
                problem["count"].as_i64().unwrap(),
            )
        })
        .collect()
}

#[sqlx::test]
async fn the_lock_waits_for_what_is_missing(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;

    let found = check(&h, &admin).await;
    assert_eq!(
        found["blocking"],
        json!([{"kind": "nobody_recorded", "place": null, "family": null, "count": 0}])
    );
    assert_eq!(
        (&found["people"], &found["families"]),
        (&json!(0), &json!(0))
    );
    assert_problem(
        &lock(&h, &admin).await,
        StatusCode::CONFLICT,
        "baseline_not_ready",
    );

    let saved = h.save(&admin, &complete(&h).await).await;
    let id = saved["id"].as_str().unwrap();
    let found = check(&h, &admin).await;
    assert_eq!(
        lines(&found["blocking"]),
        [("rt_not_checked", Some(3), None, 1)]
    );
    assert_eq!(found["blocking"][0]["place"], saved["place"]);
    assert_eq!(
        (&found["people"], &found["families"]),
        (&json!(2), &json!(1))
    );
    assert_problem(
        &lock(&h, &admin).await,
        StatusCode::CONFLICT,
        "baseline_not_ready",
    );
    tick(&h, &admin, h.rt(1, 3).await).await;

    for (spoil, repair, kind, head) in [
        (
            "UPDATE residents SET relationship = 'other' WHERE name = 'Sutrisno'",
            "UPDATE residents SET relationship = 'head' WHERE name = 'Sutrisno'",
            "no_head",
            Value::Null,
        ),
        (
            "UPDATE residents SET birth_date = NULL WHERE name = 'Wagiyem'",
            "UPDATE residents SET birth_date = '1983-07-15' WHERE name = 'Wagiyem'",
            "birth_date_missing",
            json!("Sutrisno"),
        ),
        (
            "UPDATE residents SET citizenship = NULL WHERE name = 'Wagiyem'",
            "UPDATE residents SET citizenship = 'wni' WHERE name = 'Wagiyem'",
            "citizenship_missing",
            json!("Sutrisno"),
        ),
    ] {
        run(&pool, spoil).await;
        let found = check(&h, &admin).await;
        assert_eq!(
            lines(&found["blocking"]),
            [(kind, Some(3), Some(id), 1)],
            "{kind}"
        );
        let family = &found["blocking"][0]["family"];
        assert_eq!(family["head_name"], head, "{kind}");
        assert_eq!(family["place"], saved["place"], "{kind}");
        let reply = lock(&h, &admin).await;
        assert_problem(&reply, StatusCode::CONFLICT, "baseline_not_ready");
        run(&pool, repair).await;
    }

    // A refusal stored nothing.
    assert_eq!(count(&pool, "SELECT count(*) FROM recap_months").await, 0);
    assert_eq!(h.get(STATUS, &admin).await.body["locked"], false);
    assert_eq!(check(&h, &admin).await["blocking"], json!([]));
    locked(&h, &admin).await;
}

#[sqlx::test]
async fn a_missing_nik_or_a_change_after_the_tick_only_warns(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = complete(&h).await;
    input["members"][1]["nik"] = Value::Null;
    let saved = h.save(&admin, &input).await;
    tick(&h, &admin, h.rt(1, 3).await).await;
    let id = saved["id"].as_str().unwrap();
    let missing = ("nik_missing", Some(3), Some(id), 1);
    let found = check(&h, &admin).await;
    assert_eq!(lines(&found["warnings"]), [missing]);

    let mut form = h.form(&admin, &saved["id"]).await;
    form["address"] = "Jl. Melati 9".into();
    let reply = h.put(&format!("{FAMILIES}/{id}"), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let found = check(&h, &admin).await;
    assert_eq!(
        lines(&found["warnings"]),
        [("changed_since_check", Some(3), None, 1), missing]
    );
    assert_eq!(found["blocking"], json!([]));
    locked(&h, &admin).await;
}

#[sqlx::test]
async fn the_first_month_is_this_one_or_the_next(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    ready(&h, &h.admin().await).await;
    let refused = |month: &'static str| {
        let h = &h;
        async move {
            let body = json!({"first_month": month});
            let reply = h.post(BASELINE, &h.admin().await, body).await;
            assert_problem(
                &reply,
                StatusCode::UNPROCESSABLE_ENTITY,
                "first_month_invalid",
            );
        }
    };
    let offered = || async { check(&h, &h.admin().await).await["first_months"].clone() };

    assert_eq!(offered().await, json!(["2026-11-01", "2026-12-01"]));
    for month in ["2026-10-01", "2027-01-01", "2026-11-15"] {
        refused(month).await;
    }
    let reply = h
        .post(
            BASELINE,
            &h.admin().await,
            json!({"first_month": "2026-13"}),
        )
        .await;
    assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");

    // 30 November, 18:00 UTC: it is December in the Village already.
    h.clock.advance(Duration::days(5) + Duration::hours(10));
    assert_eq!(offered().await, json!(["2026-12-01", "2027-01-01"]));
    refused("2026-11-01").await;
    refused("2027-02-01").await;
    let admin = h.admin().await;
    let reply = h
        .post(BASELINE, &admin, json!({"first_month": "2027-01-01"}))
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let status = h.get(STATUS, &admin).await.body;
    assert_eq!(status["first_month"], "2027-01-01");
    let stored: String = sqlx::query_scalar("SELECT month::text FROM recap_months")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, "2026-12-01");
}

#[sqlx::test]
async fn locking_needs_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    h.clock.advance(Duration::minutes(11));
    let reply = lock(&h, &admin).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");

    let confirmed = h.admin().await;
    locked(&h, &confirmed).await;
    let reply = h.post(UNDO, &admin, json!({})).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");
    // Looking needs neither.
    let reader = h.session(&[Permission::ResidentRead]).await;
    h.clock.advance(Duration::minutes(11));
    check(&h, &reader).await;
}

#[sqlx::test]
async fn the_baseline_is_what_was_there(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    let person = |name: &str, relationship: &str, born: &str| {
        json!({
            "name": name, "sex": "female", "relationship": relationship,
            "birth_date": born, "citizenship": "wni",
        })
    };
    let mut first = complete(&h).await;
    first["members"][0]["education"] = "senior".into();
    first["members"][0]["occupation"] = 9.into();
    first["members"][1]["education"] = "senior".into();
    // Five years old today, and tomorrow.
    add(&mut first, person("Sari", "child", "2021-11-25"));
    add(&mut first, person("Tuti", "child", "2021-11-26"));
    for name in ["Yang Wafat", "Yang Pindah"] {
        add(&mut first, person(name, "relative", "1950-01-01"));
    }
    let first = h.save(&admin, &first).await;
    let mut second = complete(&h).await;
    second["card_number"] = Value::Null;
    second["rt_id"] = json!(h.rt(2, 1).await);
    second["members"] = json!([person("Kartini", "head", "1960-05-02")]);
    second["members"][0]["citizenship"] = "wna".into();
    let second = h.save(&admin, &second).await;
    run(
        &pool,
        "UPDATE residents SET state = CASE name WHEN 'Yang Wafat' THEN 'died' ELSE 'left' END
         WHERE name LIKE 'Yang %'",
    )
    .await;
    tick(&h, &admin, h.rt(1, 3).await).await;
    tick(&h, &admin, h.rt(2, 1).await).await;
    let found = check(&h, &admin).await;
    assert_eq!(
        (&found["people"], &found["families"]),
        (&json!(5), &json!(2))
    );
    locked(&h, &admin).await;

    let counted: Vec<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT p.resident_id, p.family_id, p.hamlet_id, p.sex, p.citizenship
         FROM recap_people p JOIN residents r ON r.id = p.resident_id
         WHERE p.month = '2026-10-01' ORDER BY r.birth_date",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let line = |family: &Value, member: usize, sex: &str, citizenship: &str| {
        let uuid = |value: &Value| value.as_str().unwrap().parse::<Uuid>().unwrap();
        (
            uuid(&family["members"][member]["id"]),
            uuid(&family["id"]),
            uuid(&family["place"]["hamlet_id"]),
            sex.to_owned(),
            citizenship.to_owned(),
        )
    };
    assert_eq!(
        counted,
        [
            line(&second, 0, "female", "wna"),
            line(&first, 0, "male", "wni"),
            line(&first, 1, "female", "wni"),
            line(&first, 2, "female", "wni"),
            line(&first, 3, "female", "wni"),
        ]
    );

    let (state, figures): (String, Value) =
        sqlx::query_as("SELECT state, figures FROM recap_months")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(state, "baseline");
    assert_eq!(
        figures,
        json!({
            "as_of": "2026-11-25",
            "people": 5, "families": 2, "male": 1, "female": 4,
            "hamlets": [
                {"id": first["place"]["hamlet_id"], "name": "Mawar", "people": 4, "families": 1},
                {"id": second["place"]["hamlet_id"], "name": "Melati", "people": 1, "families": 1},
            ],
            "ages": [1, 1, 0, 2, 1],
            "education": {"senior": 2},
            "occupation": {"9": 1},
        })
    );

    // The log tells of the lock, and of nobody.
    let entry: (String, String, Value, Vec<Uuid>) = sqlx::query_as(
        "SELECT action, summary, changes, resident_ids FROM audit_entries
         WHERE object_type = 'baseline'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        entry,
        (
            "update".to_owned(),
            "Locked the Baseline".to_owned(),
            json!([{"field": "first_month", "before": null, "after": "2026-11-01"}]),
            vec![],
        )
    );
    let reply = lock(&h, &admin).await;
    assert_problem(&reply, StatusCode::CONFLICT, "population_locked");
}

/// A write that still runs as the lock arrives is part of the Baseline.
async fn locks_after_a_running_write(h: &Harness, admin: &Session) {
    let mut write = h.pool.begin().await.unwrap();
    begin_write(&mut write, Mode::Demo).await.unwrap();
    sqlx::query(
        "INSERT INTO residents
             (family_id, position, name, sex, relationship, birth_date, citizenship)
         SELECT id, 3, 'Budi', 'male', 'child', '2020-01-02', 'wni' FROM families",
    )
    .execute(&mut *write)
    .await
    .unwrap();
    let (reply, ()) = tokio::join!(lock(h, admin), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        write.commit().await.unwrap();
    });
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let people = count(&h.pool, "SELECT count(*) FROM recap_people").await;
    assert_eq!(people, 3);
}

#[sqlx::test]
async fn locking_waits_for_a_running_write(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locks_after_a_running_write(&h, &admin).await;
}

/// The write is then the first one, which creates the row.
#[sqlx::test]
async fn locking_waits_for_the_write_that_creates_the_row(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    run(&pool, "DELETE FROM population_state").await;
    locks_after_a_running_write(&h, &admin).await;
}

#[sqlx::test]
async fn the_undo_leaves_nothing(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    let reply = h.post(UNDO, &admin, json!({})).await;
    assert_problem(&reply, StatusCode::CONFLICT, "population_not_locked");
    let saved = ready(&h, &admin).await;
    let reply = h.post(UNDO, &admin, json!({})).await;
    assert_problem(&reply, StatusCode::CONFLICT, "population_not_locked");
    let before = h.get(STATUS, &admin).await.body;

    locked(&h, &admin).await;
    assert_eq!(
        h.get(STATUS, &admin).await.body,
        json!({"mode": "demo", "locked": true, "first_month": "2026-11-01", "can_undo": true})
    );
    let path = format!("{FAMILIES}/{}", saved["id"].as_str().unwrap());
    let mut form = h.form(&admin, &saved["id"]).await;
    form["address"] = "Jl. Melati 9".into();
    let reply = h.remove(&admin, &saved).await;
    assert_problem(&reply, StatusCode::CONFLICT, "population_locked");

    let reply = h.post(UNDO, &admin, json!({})).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    for left in [
        "SELECT count(*) FROM recap_months",
        "SELECT count(*) FROM recap_people",
        "SELECT count(*) FROM population_state
         WHERE num_nonnulls(locked_at, locked_by, first_month, first_change_at) > 0",
    ] {
        assert_eq!(count(&pool, left).await, 0, "{left}");
    }
    assert_eq!(h.get(STATUS, &admin).await.body, before);
    let edited = h.put(&path, &admin, form).await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    let reply = h.remove(&admin, &edited.body).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);

    ready(&h, &admin).await;
    locked(&h, &admin).await;
    let entries: Vec<String> = sqlx::query_scalar(
        "SELECT summary FROM audit_entries WHERE object_type = 'baseline' ORDER BY at, id",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        entries,
        [
            "Locked the Baseline",
            "Unlocked the Baseline",
            "Locked the Baseline"
        ]
    );
}

#[sqlx::test]
async fn the_undo_ends_with_the_first_change(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    let first = h.clock.now_for_test();
    let mut conn = pool.acquire().await.unwrap();
    for later in [Duration::ZERO, Duration::hours(1)] {
        mark_changed(&mut conn, first + later).await.unwrap();
    }
    let state = begin_locked(&mut conn, Mode::Demo).await.unwrap();
    assert_eq!(state.first_change_at, Some(first));
    assert_eq!(state.first_month.to_string(), "2026-11-01");

    let reply = h.post(UNDO, &admin, json!({})).await;
    assert_problem(&reply, StatusCode::CONFLICT, "baseline_in_use");
    let status = h.get(STATUS, &admin).await.body;
    assert_eq!(status["can_undo"], false);
    assert_eq!(status["locked"], true);
}

/// Before the lock there is nothing to undo, so nothing can end the undo.
#[sqlx::test]
async fn a_change_before_the_lock_is_not_the_first(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    let mut conn = pool.acquire().await.unwrap();
    mark_changed(&mut conn, h.clock.now_for_test())
        .await
        .unwrap();
    locked(&h, &admin).await;
    assert_eq!(h.get(STATUS, &admin).await.body["can_undo"], true);
}

/// A month in which nothing happened can be closed too. It opens with the
/// Baseline, which then has to stay.
#[sqlx::test]
async fn the_undo_ends_with_a_stored_month(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    store_month(&pool, "closed").await;
    let reply = h.post(UNDO, &admin, json!({})).await;
    assert_problem(&reply, StatusCode::CONFLICT, "baseline_in_use");
    assert_eq!(h.get(STATUS, &admin).await.body["can_undo"], false);
}

/// Store November as a later task will: with the people of the Baseline.
async fn store_month(pool: &PgPool, state: &str) {
    sqlx::query(
        "INSERT INTO recap_months (month, state, recap, figures, stored_at, stored_by)
         SELECT '2026-11-01', $1, '{}', figures, stored_at, stored_by FROM recap_months",
    )
    .bind(state)
    .execute(pool)
    .await
    .unwrap();
    run(
        pool,
        "INSERT INTO recap_people
         SELECT '2026-11-01', resident_id, family_id, hamlet_id, sex, citizenship
         FROM recap_people",
    )
    .await;
}

/// Run a statement as the application's role and take it back; the SQLSTATE
/// when it is refused.
async fn as_app(pool: &PgPool, sql: &str) -> Option<String> {
    as_app_after(pool, "", sql).await
}

/// As [`as_app`], in a session where the role ran `first` before.
async fn as_app_after(pool: &PgPool, first: &str, sql: &str) -> Option<String> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL ROLE pranata_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(first))
        .execute(&mut *tx)
        .await
        .unwrap();
    let result = sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(&mut *tx)
        .await;
    match result {
        Ok(done) => {
            assert!(done.rows_affected() > 0, "{sql} found nothing");
            None
        }
        Err(error) => Some(
            error
                .as_database_error()
                .and_then(sqlx::error::DatabaseError::code)
                .unwrap()
                .into_owned(),
        ),
    }
}

/// What the triggers answer.
const KEPT: Option<&str> = Some("23001");

#[sqlx::test]
async fn nothing_is_deleted_after_the_lock(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    assert_eq!(as_app(&pool, "DELETE FROM residents").await, None);
    locked(&h, &admin).await;
    for statement in [
        "DELETE FROM families",
        "DELETE FROM residents",
        "DELETE FROM recap_months",
        "DELETE FROM recap_people",
        "UPDATE recap_months SET figures = '{}'",
        "UPDATE recap_people SET sex = 'male'",
        // Nor does anybody join it, and there is no second one.
        "INSERT INTO recap_people SELECT * FROM recap_people",
        "INSERT INTO recap_months (month, state, figures, stored_at, stored_by)
         SELECT '2026-09-01', state, figures, stored_at, stored_by FROM recap_months",
    ] {
        let refused = as_app(&pool, statement).await;
        assert_eq!(refused.as_deref(), KEPT, "{statement}");
    }
    for table in ["families", "residents", "recap_months", "recap_people"] {
        let refused = as_app(&pool, &format!("TRUNCATE {table} CASCADE")).await;
        assert_eq!(refused.as_deref(), Some("42501"), "{table}");
    }
    // People are still corrected.
    assert_eq!(
        as_app(&pool, "UPDATE residents SET notes = 'Benar'").await,
        None
    );
}

/// A closed month can be reopened; a Sent one never changes, nor does anything
/// come into it.
#[sqlx::test]
async fn only_a_sent_month_is_final(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    store_month(&pool, "closed").await;
    run(
        &pool,
        "INSERT INTO recap_prints (month, kind, pdf, resident_ids)
         VALUES ('2026-11-01', 'recap', '', '{}')",
    )
    .await;
    let statements = [
        "UPDATE recap_people SET sex = 'male' WHERE month = '2026-11-01'",
        "DELETE FROM recap_people WHERE month = '2026-11-01'",
        "UPDATE recap_prints SET pdf = 'x'",
        "DELETE FROM recap_prints",
        "INSERT INTO recap_prints (month, kind, pdf, resident_ids)
         VALUES ('2026-11-01', 'mutations', '', '{}')",
        "UPDATE recap_months SET sent_note = 'Diantar' WHERE state <> 'baseline'",
    ];
    for statement in statements {
        assert_eq!(as_app(&pool, statement).await, None, "{statement}");
    }
    // It becomes Sent and nothing else, and it stays that month.
    for statement in [
        "UPDATE recap_months SET state = 'baseline' WHERE state = 'closed'",
        "UPDATE recap_months SET month = '2026-12-01' WHERE state = 'closed'",
        "INSERT INTO recap_months (month, state, recap, figures, stored_at, stored_by)
         SELECT '2026-12-01', 'sent', '{}', figures, stored_at, stored_by
         FROM recap_months LIMIT 1",
        // What belongs to it does not go to the Baseline.
        "UPDATE recap_people SET month = '2026-10-01' WHERE month = '2026-11-01'",
        "UPDATE recap_prints SET month = '2026-10-01'",
    ] {
        let refused = as_app(&pool, statement).await;
        assert_eq!(refused.as_deref(), KEPT, "{statement}");
    }

    let sent = "UPDATE recap_months SET state = 'sent', sent_on = '2026-12-01', sent_at = now(),
                    sent_by = stored_by
                WHERE state = 'closed'";
    assert_eq!(as_app(&pool, sent).await, None);
    run(&pool, sent).await;
    run(
        &pool,
        "INSERT INTO recap_months (month, state, recap, figures, stored_at, stored_by)
         SELECT '2026-12-01', 'closed', '{}', figures, stored_at, stored_by
         FROM recap_months LIMIT 1",
    )
    .await;
    run(
        &pool,
        "INSERT INTO recap_people
         SELECT '2026-12-01', resident_id, family_id, hamlet_id, sex, citizenship
         FROM recap_people WHERE month = '2026-11-01'",
    )
    .await;
    run(
        &pool,
        "INSERT INTO recap_prints (month, kind, pdf, resident_ids)
         VALUES ('2026-12-01', 'mutations', '', '{}')",
    )
    .await;
    for statement in statements.into_iter().chain([
        "DELETE FROM recap_months WHERE state = 'sent'",
        "UPDATE recap_months SET state = 'closed' WHERE state = 'sent'",
        "INSERT INTO recap_people SELECT * FROM recap_people WHERE month = '2026-11-01'",
        "UPDATE recap_people SET month = '2026-11-01' WHERE month = '2026-12-01'",
        "UPDATE recap_prints SET month = '2026-11-01' WHERE month = '2026-12-01'",
    ]) {
        let refused = as_app(&pool, statement).await;
        assert_eq!(refused.as_deref(), KEPT, "{statement}");
    }
    let refused = as_app(&pool, "TRUNCATE recap_prints").await;
    assert_eq!(refused.as_deref(), Some("42501"));
}

/// A Sent month is never repaired, so the database takes none that is incomplete.
#[sqlx::test]
async fn a_stored_month_is_whole(pool: PgPool) {
    const INCOMPLETE: Option<&str> = Some("23514");
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    // The Baseline counts nothing.
    let counted = "INSERT INTO recap_months (month, state, recap, figures, stored_at, stored_by)
         SELECT '2026-10-01', 'baseline', '{}', '{}', now(), id FROM users LIMIT 1";
    assert_eq!(as_app(&pool, counted).await.as_deref(), INCOMPLETE);
    locked(&h, &admin).await;
    let uncounted = "INSERT INTO recap_months (month, state, figures, stored_at, stored_by)
         SELECT '2026-11-01', 'closed', figures, stored_at, stored_by FROM recap_months";
    assert_eq!(as_app(&pool, uncounted).await.as_deref(), INCOMPLETE);

    store_month(&pool, "closed").await;
    for change in [
        "recap = NULL",
        // Only a Sent month tells when it went and who said so.
        "sent_on = '2026-12-01'",
        "sent_at = now()",
        "sent_by = stored_by",
        // And it tells all of it.
        "state = 'sent'",
        "state = 'sent', sent_at = now(), sent_by = stored_by",
        "state = 'sent', sent_on = '2026-12-01', sent_by = stored_by",
        "state = 'sent', sent_on = '2026-12-01', sent_at = now()",
        "state = 'sent', sent_on = '2026-12-01', sent_at = now(), sent_by = stored_by, recap = NULL",
    ] {
        let statement = format!("UPDATE recap_months SET {change} WHERE state = 'closed'");
        let refused = as_app(&pool, &statement).await;
        assert_eq!(refused.as_deref(), INCOMPLETE, "{change}");
    }
}

/// A change that no month counted yet.
const A_CHANGE: &str = "INSERT INTO population_changes (id, kind, happened_on, record_correction,
                                    digest, recorded_at, recorded_by)
     SELECT gen_random_uuid(), 'death', '2026-11-20', false, '', now(), id FROM users LIMIT 1";

/// Whoever may connect may also create temporary tables, and those come before
/// the real ones of the same name.
#[sqlx::test]
async fn the_guards_look_at_the_real_tables(pool: PgPool) {
    const EMPTY_ONES: &str = "CREATE TEMP TABLE recap_months (LIKE public.recap_months);
         CREATE TEMP TABLE population_state (LIKE public.population_state);
         CREATE TEMP TABLE population_changes (LIKE public.population_changes)";
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    store_month(&pool, "closed").await;
    for statement in [
        "INSERT INTO recap_prints (month, kind, pdf, resident_ids)
         VALUES ('2026-11-01', 'recap', '', '{}')",
        "INSERT INTO population_changes (id, kind, happened_on, record_correction, digest,
                                         recorded_at, recorded_by, counted_in)
         SELECT gen_random_uuid(), 'death', '2026-11-20', false, '', now(), id, '2026-11-01'
         FROM users LIMIT 1",
        "UPDATE recap_months SET state = 'sent', sent_on = '2026-12-01', sent_at = now(),
                                 sent_by = stored_by
         WHERE state = 'closed'",
    ] {
        run(&pool, statement).await;
    }
    // One for each guard.
    for statement in [
        "DELETE FROM public.residents",
        "DELETE FROM public.recap_prints",
        "DELETE FROM public.recap_months WHERE state = 'sent'",
        "INSERT INTO public.recap_months (month, state, figures, stored_at, stored_by)
         SELECT '2026-09-01', state, figures, stored_at, stored_by
         FROM public.recap_months WHERE state = 'baseline'",
        "UPDATE public.population_changes SET counted_in = NULL",
        "UPDATE public.population_state SET locked_at = NULL, first_month = NULL",
    ] {
        let refused = as_app_after(&pool, EMPTY_ONES, statement).await;
        assert_eq!(refused.as_deref(), KEPT, "{statement}");
    }
    run(&pool, "UPDATE population_state SET first_change_at = now()").await;
    let forget = "UPDATE public.population_state SET first_change_at = NULL";
    let refused = as_app_after(&pool, EMPTY_ONES, forget).await;
    assert_eq!(refused.as_deref(), KEPT);
}

/// The application deletes a closed month from the outside in.
#[sqlx::test]
async fn a_closed_month_can_be_deleted(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    store_month(&pool, "closed").await;
    run(
        &pool,
        "INSERT INTO recap_prints (month, kind, pdf, resident_ids)
         VALUES ('2026-11-01', 'recap', '', '{}')",
    )
    .await;
    let mut tx = pool.begin().await.unwrap();
    for statement in [
        "SET LOCAL ROLE pranata_app",
        "DELETE FROM recap_people WHERE month = '2026-11-01'",
        "DELETE FROM recap_prints WHERE month = '2026-11-01'",
        "DELETE FROM recap_months WHERE month = '2026-11-01'",
    ] {
        sqlx::query(statement).execute(&mut *tx).await.unwrap();
    }
    tx.commit().await.unwrap();
    let left = count(&pool, "SELECT count(*) FROM recap_months").await;
    assert_eq!(left, 1);
}

/// What was counted since the lock would be without its opening balance.
#[sqlx::test]
async fn the_lock_stays_once_something_follows_it(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    let unlock = "UPDATE population_state SET locked_at = NULL, first_month = NULL";
    assert_eq!(as_app(&pool, unlock).await, None);

    let changed = "UPDATE population_state SET first_change_at = now()";
    run(&pool, changed).await;
    for statement in [
        unlock,
        "UPDATE population_state
         SET locked_at = NULL, first_month = NULL, first_change_at = NULL",
    ] {
        let refused = as_app(&pool, statement).await;
        assert_eq!(refused.as_deref(), KEPT, "{statement}");
    }
    run(&pool, "UPDATE population_state SET first_change_at = NULL").await;
    assert_eq!(as_app(&pool, unlock).await, None);
    store_month(&pool, "closed").await;
    assert_eq!(as_app(&pool, unlock).await.as_deref(), KEPT);
}

/// Without the first change the undo of the lock would be open again, which
/// deletes the Baseline that those after it were counted from.
#[sqlx::test]
async fn the_first_change_is_not_forgotten(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    locked(&h, &admin).await;
    let changed = "UPDATE population_state SET first_change_at = now()";
    run(&pool, changed).await;
    let forget = "UPDATE population_state SET first_change_at = NULL";
    let refused = as_app_after(&pool, A_CHANGE, forget).await;
    assert_eq!(refused.as_deref(), KEPT);
    // One that is voided still names people of the Baseline.
    let void = "UPDATE population_changes SET voided_at = now(), voided_by = recorded_by,
                    void_reason = 'Salah catat', void_seq = nextval('population_change_seq')";
    let refused = as_app_after(&pool, &format!("{A_CHANGE}; {void}"), forget).await;
    assert_eq!(refused.as_deref(), KEPT);
    store_month(&pool, "closed").await;
    assert_eq!(as_app(&pool, forget).await.as_deref(), KEPT);
}

/// Before the lock corrections run beside each other. After it they take
/// turns, so that each can mark the first change.
#[sqlx::test]
async fn corrections_take_turns_only_after_the_lock(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let begin = || async {
        let mut tx = pool.begin().await.unwrap();
        let state = begin_any(&mut tx, Mode::Demo).await.unwrap();
        (tx, state)
    };
    // The first creates the row.
    let (first, state) = begin().await;
    assert!(state.is_none());
    first.commit().await.unwrap();
    let (one, _) = begin().await;
    let (two, state) = begin().await;
    assert!(state.is_none());
    drop((one, two));

    // Both wait for the lock and find it done.
    let mut locking = pool.begin().await.unwrap();
    sqlx::query("UPDATE population_state SET locked_at = now(), first_month = '2026-11-01'")
        .execute(&mut *locking)
        .await
        .unwrap();
    let correct = || async {
        let (mut tx, state) = begin().await;
        assert_eq!(state.unwrap().first_month.to_string(), "2026-11-01");
        mark_changed(&mut tx, h.clock.now_for_test()).await.unwrap();
        tx.commit().await.unwrap();
    };
    tokio::join!(correct(), correct(), async {
        common::wait_for_lock_waits(&pool, 2).await;
        locking.commit().await.unwrap();
    });

    let (held, _) = begin().await;
    tokio::join!(correct(), async {
        common::wait_for_a_lock_wait(&pool).await;
        held.commit().await.unwrap();
    });
}

#[sqlx::test]
async fn a_change_needs_the_lock_and_the_right_kind_of_data(pool: PgPool) {
    let mut conn = pool.acquire().await.unwrap();
    let refusal = begin_locked(&mut conn, Mode::Demo).await.unwrap_err();
    assert_eq!(refusal.to_string(), "conflict: population_not_locked");
    begin_write(&mut conn, Mode::Demo).await.unwrap();
    let refusal = begin_locked(&mut conn, Mode::Demo).await.unwrap_err();
    assert_eq!(refusal.to_string(), "conflict: population_not_locked");

    let h = Harness::new(pool.clone()).await;
    for locked in [false, true] {
        if locked {
            h.lock_baseline().await;
        }
        for refusal in [
            begin_any(&mut conn, Mode::Real).await.unwrap_err(),
            begin_locked(&mut conn, Mode::Real).await.unwrap_err(),
        ] {
            assert_eq!(
                refusal.to_string(),
                "forbidden: resident_data_mode_mismatch"
            );
        }
    }
}

#[sqlx::test]
async fn the_session_tells_whether_it_is_locked(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    ready(&h, &admin).await;
    assert_eq!(h.get(ME, &admin).await.body["population_locked"], false);
    locked(&h, &admin).await;
    assert_eq!(h.get(ME, &admin).await.body["population_locked"], true);
    // With the switch off nothing is said about population data.
    let off = Harness::with_mode(pool, ResidentData::Off).await;
    let reply = off.call(Method::GET, ME, Some(&admin), None).await;
    assert_eq!(reply.body["population_locked"], false);
}

/// Release 0.11.0 reads a word it does not know as not known (D-50), so none
/// is added while it can be rolled back to.
#[sqlx::test]
async fn the_card_lists_did_not_change(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let lists = h.get("/api/admin/population/lists", &reader).await.body;
    let occupations: Vec<i64> = (1..=99).collect();
    let expected = json!({
        "sex": ["male", "female"],
        "relationship": [
            "head", "husband", "wife", "child", "child_in_law", "grandchild", "parent",
            "parent_in_law", "relative", "helper", "other",
        ],
        "marital_status": ["single", "married", "divorced", "widowed", "ended"],
        "religion": [
            "islam", "protestant", "catholic", "hindu", "buddhist", "confucian", "belief",
        ],
        "education": [
            "none", "primary_unfinished", "primary", "junior", "senior", "diploma_2",
            "diploma_3", "bachelor", "master", "doctor",
        ],
        "occupation": occupations,
        "citizenship": ["wni", "wna"],
        "reads": ["l", "d", "a", "al", "ad", "ald"],
    });
    let codes: Value = lists
        .as_object()
        .unwrap()
        .iter()
        .map(|(list, choices)| {
            let choices = choices.as_array().unwrap();
            let codes: Vec<Value> = choices.iter().map(|c| c["value"].clone()).collect();
            (list.clone(), json!(codes))
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    assert_eq!(codes, expected);
}
