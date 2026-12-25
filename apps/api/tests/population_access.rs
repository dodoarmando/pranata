mod common;
mod population_harness;

use axum::http::{Method, StatusCode, header};
use population_harness::{Harness, assert_problem, population_operations};
use pranata::{
    access::Permission,
    config::ResidentData,
    population::{access::Mode, state::begin_write},
};
use serde_json::json;
use sqlx::PgPool;

const STATUS: &str = "/api/admin/population/status";

/// The Permission each population operation asks for. An operation without an
/// entry fails `every_operation_asks_for_its_permission`.
const REQUIRED: &[(&str, Permission)] = &[
    ("getPopulationStatus", Permission::ResidentRead),
    ("getPopulationLists", Permission::ResidentRead),
];

#[sqlx::test]
async fn the_switch_answers_for_every_population_endpoint(pool: PgPool) {
    let h = Harness::with_mode(pool, ResidentData::Off).await;
    let admin = h.admin().await;
    for (method, path, _) in population_operations() {
        let reply = h.send(method.clone(), &path, &admin).await;
        assert_problem(&reply, StatusCode::FORBIDDEN, "resident_data_disabled");
    }
}

#[sqlx::test]
async fn a_visitor_is_asked_to_sign_in_before_the_switch_is_mentioned(pool: PgPool) {
    let h = Harness::with_mode(pool, ResidentData::Off).await;
    let reply = h.call(Method::GET, STATUS, None, None).await;
    assert_problem(&reply, StatusCode::UNAUTHORIZED, "unauthenticated");
}

#[sqlx::test]
async fn demo_and_real_never_mix(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    begin_write(&mut pool.acquire().await.unwrap(), Mode::Demo)
        .await
        .unwrap();
    let real = Harness::with_mode(pool.clone(), ResidentData::Real).await;
    let reply = real.get(STATUS, &real.admin().await).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "resident_data_mode_mismatch");
    // Nor may anything be written.
    let refused = begin_write(&mut pool.acquire().await.unwrap(), Mode::Real).await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "forbidden: resident_data_mode_mismatch"
    );
    let still = h.get(STATUS, &h.admin().await).await;
    assert_eq!(still.status, StatusCode::OK, "{}", still.body);
}

/// A real Village's backup restored on a demo server.
#[sqlx::test]
async fn real_data_is_not_shown_by_a_demo_server(pool: PgPool) {
    begin_write(&mut pool.acquire().await.unwrap(), Mode::Real)
        .await
        .unwrap();
    let h = Harness::new(pool).await;
    let reply = h.get(STATUS, &h.admin().await).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "resident_data_mode_mismatch");
}

#[sqlx::test]
async fn status_says_what_is_held_and_whether_it_is_locked(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let reader = h.session(&[Permission::ResidentRead]).await;

    // Before the first write there is no row, and nothing is locked.
    let reply = h.get(STATUS, &reader).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body, json!({"mode": "demo", "locked": false}));
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");

    h.lock_baseline().await;
    let reply = h.get(STATUS, &reader).await;
    assert_eq!(reply.body, json!({"mode": "demo", "locked": true}));

    let refused = begin_write(&mut pool.acquire().await.unwrap(), Mode::Demo).await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "conflict: population_locked"
    );
}

/// R2-C locks the Baseline with an `UPDATE`; no write may still be running
/// when it lands.
#[sqlx::test]
async fn locking_the_baseline_waits_for_a_running_write(pool: PgPool) {
    begin_write(&mut pool.acquire().await.unwrap(), Mode::Demo)
        .await
        .unwrap();
    let mut write = pool.begin().await.unwrap();
    begin_write(&mut write, Mode::Demo).await.unwrap();

    let locker = pool.clone();
    let lock = tokio::spawn(async move {
        sqlx::query("UPDATE population_state SET locked_at = now()")
            .execute(&locker)
            .await
            .unwrap()
            .rows_affected()
    });
    common::wait_for_a_lock_wait(&pool).await;
    assert!(!lock.is_finished());

    write.commit().await.unwrap();
    assert_eq!(lock.await.unwrap(), 1);
}

/// The row is the only record of demo or real and of the lock.
#[sqlx::test]
async fn the_app_cannot_delete_what_the_database_holds(pool: PgPool) {
    begin_write(&mut pool.acquire().await.unwrap(), Mode::Demo)
        .await
        .unwrap();
    // Runtime SQL on purpose: the statements run under `SET LOCAL ROLE`.
    for statement in ["DELETE FROM population_state", "TRUNCATE population_state"] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE pranata_app")
            .execute(&mut *tx)
            .await
            .unwrap();
        let error = sqlx::query(statement).execute(&mut *tx).await.unwrap_err();
        let code = error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code);
        assert_eq!(code.as_deref(), Some("42501"), "{statement}");
    }
    // It still writes: `begin_write` holds the row, and the lock updates it.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL ROLE pranata_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    begin_write(&mut tx, Mode::Demo).await.unwrap();
    sqlx::query("UPDATE population_state SET locked_at = now()")
        .execute(&mut *tx)
        .await
        .unwrap();
}

#[sqlx::test]
async fn the_lists_come_with_the_words_on_the_card(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let reply = h.get("/api/admin/population/lists", &reader).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body["sex"],
        json!([
            {"value": "male", "label": "Laki-laki"},
            {"value": "female", "label": "Perempuan"},
        ])
    );
    assert_eq!(
        reply.body["occupation"][8],
        json!({"value": 9, "label": "Petani/Pekebun"})
    );
    for (list, length) in [
        ("relationship", 11),
        ("marital_status", 5),
        ("religion", 7),
        ("education", 10),
        ("occupation", 99),
        ("citizenship", 2),
        ("reads", 6),
    ] {
        assert_eq!(reply.body[list].as_array().unwrap().len(), length, "{list}");
    }
}

#[sqlx::test]
async fn refusals_are_not_stored_either(pool: PgPool) {
    let h = Harness::with_mode(pool, ResidentData::Off).await;
    let reply = h.get(STATUS, &h.admin().await).await;
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
}

#[sqlx::test]
async fn every_operation_asks_for_its_permission(pool: PgPool) {
    let h = Harness::new(pool).await;
    let operations = population_operations();
    for (method, path, id) in &operations {
        let (_, needed) = REQUIRED
            .iter()
            .find(|(operation, _)| operation == id)
            .unwrap_or_else(|| panic!("{id} has no entry in REQUIRED"));
        // Everything except the Permission and what would include it.
        let others: Vec<Permission> = Permission::ALL
            .into_iter()
            .filter(|p| p != needed && !p.implied().contains(needed))
            .collect();
        let reply = h
            .send(method.clone(), path, &h.session(&others).await)
            .await;
        assert_problem(&reply, StatusCode::FORBIDDEN, "permission_denied");

        let holder = h.session(&[*needed]).await;
        let reply = h.send(method.clone(), path, &holder).await;
        assert_ne!(reply.status, StatusCode::FORBIDDEN, "{id}: {}", reply.body);
    }
    for (id, _) in REQUIRED {
        assert!(
            operations.iter().any(|(_, _, operation)| operation == id),
            "REQUIRED names {id}, which is no operation"
        );
    }
}
