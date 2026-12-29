mod common;
mod population_harness;

use axum::http::{Method, StatusCode, header};
use population_harness::{
    BASELINE, CARD, FAMILIES, Harness, Reply, SUTRISNO, WAGIYEM, add, assert_problem, child,
    family, import_file, import_fixture, population_operations,
};
use pranata::{
    access::Permission,
    config::ResidentData,
    population::{access::Mode, state::begin_write},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

const STATUS: &str = "/api/admin/population/status";

/// The Permission each population operation asks for. An operation without an
/// entry fails `every_operation_asks_for_its_permission`.
const REQUIRED: &[(&str, Permission)] = &[
    ("getPopulationStatus", Permission::ResidentRead),
    ("getPopulationLists", Permission::ResidentRead),
    ("createFamily", Permission::ResidentWrite),
    ("getFamily", Permission::ResidentRead),
    ("revealFamily", Permission::ResidentSensitive),
    ("updateFamily", Permission::ResidentWrite),
    ("deleteFamily", Permission::ResidentWrite),
    ("getResident", Permission::ResidentRead),
    ("revealResident", Permission::ResidentSensitive),
    ("transferResident", Permission::ResidentWrite),
    ("lookupResidents", Permission::ResidentWrite),
    ("searchResidents", Permission::ResidentRead),
    ("searchFamilies", Permission::ResidentRead),
    ("getPopulationProgress", Permission::ResidentRead),
    ("listRtFamilies", Permission::ResidentRead),
    ("setRtCheck", Permission::ResidentWrite),
    ("printCheckList", Permission::ResidentRead),
    ("printResidents", Permission::ResidentRead),
    ("printResidentRecord", Permission::ResidentSensitive),
    ("checkImport", Permission::ResidentWrite),
    ("takeImport", Permission::ResidentWrite),
    ("getLockCheck", Permission::ResidentRead),
    ("lockBaseline", Permission::ResidentWrite),
    ("undoLock", Permission::ResidentWrite),
    ("recordBirth", Permission::ResidentWrite),
    ("recordDeath", Permission::ResidentWrite),
    ("recordArrival", Permission::ResidentWrite),
    ("recordDeparture", Permission::ResidentWrite),
    ("moveFamilies", Permission::ResidentWrite),
    ("regroupFamilies", Permission::ResidentWrite),
    ("listChanges", Permission::ResidentRead),
    ("getChange", Permission::ResidentRead),
    ("voidChange", Permission::ResidentWrite),
    ("listMonths", Permission::ResidentRead),
    ("getMonth", Permission::ResidentRead),
    ("getSigners", Permission::ResidentRead),
    ("printRecap", Permission::ResidentRead),
    ("printMutations", Permission::ResidentRead),
    ("printResidentRegister", Permission::ResidentSensitive),
    ("closeMonth", Permission::ResidentWrite),
    ("reopenMonth", Permission::ResidentWrite),
    ("sendMonth", Permission::ResidentWrite),
    ("createStay", Permission::ResidentWrite),
    ("updateStay", Permission::ResidentWrite),
    ("listStays", Permission::ResidentRead),
    ("getStay", Permission::ResidentRead),
    ("revealStay", Permission::ResidentSensitive),
    ("endStay", Permission::ResidentWrite),
    ("voidStay", Permission::ResidentWrite),
    ("printStayRegister", Permission::ResidentSensitive),
];

/// The only operations that may answer with a full NIK or family card number
/// (D-68). The import repeats those of the file it was sent, never one that is
/// stored.
const SHOWS_NUMBERS: &[&str] = &[
    "revealFamily",
    "revealResident",
    "printResidents",
    "printResidentRecord",
    "printResidentRegister",
    "revealStay",
    "printStayRegister",
];

/// The operations that take a file. The one sent holds the example Family,
/// which is then found by its numbers.
const IMPORTS: &[&str] = &["checkImport", "takeImport"];

/// The example Family as stored, and another one.
struct Stored {
    /// Its form, full numbers included.
    form: Value,
    other: Value,
}

/// What a reader of the answer sees: a PDF's text, or the JSON.
fn answer_of(reply: &Reply) -> String {
    let pdf = reply
        .headers
        .get(header::CONTENT_TYPE)
        .is_some_and(|kind| kind == "application/pdf");
    if pdf {
        common::pdf_text(&reply.bytes).join("\n")
    } else {
        reply.body.to_string()
    }
}

/// The header of a dated change of today.
fn event() -> Value {
    json!({"id": Uuid::new_v4(), "happened_on": "2026-11-25"})
}

/// The example Family gets a child.
fn birth(stored: &Stored) -> Value {
    let mut sari = child("Sari");
    sari["citizenship"] = "wni".into();
    json!({
        "header": event(), "family": stored.form["id"],
        "updated_at": stored.form["updated_at"], "child": sari,
    })
}

/// Wagiyem dies.
fn death(stored: &Stored) -> Value {
    json!({
        "header": event(), "resident": stored.form["members"][1]["id"],
        "updated_at": stored.form["updated_at"],
    })
}

/// The example Family leaves.
fn departure(stored: &Stored) -> Value {
    let residents = [0, 1].map(|n| stored.form["members"][n]["id"].clone());
    json!({
        "header": event(), "family": stored.form["id"],
        "updated_at": stored.form["updated_at"],
        "residents": residents,
    })
}

/// The example Family goes to another RT.
fn moving(stored: &Stored, rt: Uuid) -> Value {
    json!({
        "header": event(), "rt_id": rt,
        "families": [{"family": stored.form["id"], "updated_at": stored.form["updated_at"]}],
    })
}

/// Wagiyem gets a card of her own.
fn split(stored: &Stored, rt: Uuid) -> Value {
    let wagiyem = &stored.form["members"][1]["id"];
    json!({
        "header": event(),
        "target": {"new": {"id": Uuid::new_v4(), "rt_id": rt}},
        "movers": [{"resident": wagiyem, "relationship": "head"}],
        "sources": [{"family": stored.form["id"], "updated_at": stored.form["updated_at"]}],
    })
}

/// Record a dated change, and answer with its id.
async fn record(h: &Harness, kind: &str, body: Value) -> Value {
    let path = format!("/api/admin/population/changes/{kind}");
    let reply = h.post(&path, &h.admin().await, body).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body["id"].clone()
}

/// The id in the path and the body with which `operation` finds the example
/// Family, once the database is as the operation needs it. An operation
/// without a line fails `full_numbers_come_only_from_a_reveal`.
async fn request(h: &Harness, operation: &str, stored: &Stored) -> (Value, Value) {
    let family = stored.form["id"].clone();
    let sutrisno = stored.form["members"][0]["id"].clone();
    match operation {
        "getPopulationStatus"
        | "getPopulationLists"
        | "getPopulationProgress"
        | "getLockCheck"
        | "getSigners" => (Value::Null, json!({})),
        "lockBaseline" => {
            h.ready_to_lock().await;
            (Value::Null, json!({"first_month": "2026-11-01"}))
        }
        "undoLock" => {
            h.lock_baseline().await;
            (Value::Null, json!({}))
        }
        // The same save again, which answers with the Family.
        "createFamily" => {
            let mut form = stored.form.clone();
            for member in form["members"].as_array_mut().unwrap() {
                member["id"] = Value::Null;
            }
            (Value::Null, form)
        }
        "getFamily" | "revealFamily" => (family, json!({})),
        "deleteFamily" => (family, json!({"updated_at": stored.form["updated_at"]})),
        "updateFamily" => {
            let mut form = stored.form.clone();
            form["address"] = "Jl. Melati 9".into();
            (family, form)
        }
        "getResident" | "revealResident" => (sutrisno, json!({})),
        "transferResident" => (
            stored.other["members"][1]["id"].clone(),
            json!({
                "family_id": family, "relationship": "relative",
                "updated_at": stored.other["updated_at"],
            }),
        ),
        "lookupResidents" => (
            Value::Null,
            json!({
                "card_number": CARD, "nik": SUTRISNO, "name": "Sutrisno",
                "birth_date": "1980-03-12",
            }),
        ),
        "searchResidents" => (Value::Null, json!({"filter": {"text": CARD}})),
        "searchFamilies" => (Value::Null, json!({"filter": {"text": SUTRISNO}})),
        "listRtFamilies" => (stored.form["rt_id"].clone(), json!({})),
        "setRtCheck" => (stored.form["rt_id"].clone(), json!({"checked": true})),
        "checkImport" | "takeImport" => (Value::Null, Value::Null),
        "printCheckList" => (stored.form["rt_id"].clone(), json!({"paper": "f4"})),
        "printResidents" => (Value::Null, json!({"filter": {}, "with_numbers": true})),
        "printResidentRecord" => (sutrisno, json!({"paper": "f4"})),
        "printResidentRegister" => (Value::Null, json!({"scope": {"kind": "village"}})),
        "listMonths" | "getMonth" | "printRecap" | "printMutations" => {
            november(h, stored).await;
            (Value::Null, json!({}))
        }
        "closeMonth" => {
            november(h, stored).await;
            h.clock.advance(Duration::days(10));
            (Value::Null, json!({}))
        }
        "reopenMonth" | "sendMonth" => {
            november(h, stored).await;
            h.clock.advance(Duration::days(10));
            let (path, admin) = ("/api/admin/population/months/2026-11", h.admin().await);
            let close = format!("{path}/close");
            let closed = h.post(&close, &admin, json!({})).await;
            assert_eq!(closed.status, StatusCode::NO_CONTENT, "{}", closed.body);
            let body = if operation == "sendMonth" {
                let closed_at = &h.get(path, &admin).await.body["closed_at"];
                json!({"sent_on": "2026-12-05", "closed_at": closed_at})
            } else {
                json!({})
            };
            (Value::Null, body)
        }
        "createStay" | "updateStay" | "listStays" | "getStay" | "revealStay" | "endStay"
        | "voidStay" | "printStayRegister" => stay_request(h, operation).await,
        _ => {
            h.lock_baseline().await;
            change_request(h, operation, stored).await
        }
    }
}

/// As [`request`], for the operations on Temporary Stays: who stays shows the NIK of
/// Sutrisno.
async fn stay_request(h: &Harness, operation: &str) -> (Value, Value) {
    let mut stay = json!({
        "id": Uuid::new_v4(), "name": "Bejo", "sex": "male", "identity_number": SUTRISNO,
        "age": 34, "nationality": "wni", "host_name": "Wagiyem", "arrived_on": "2026-11-20",
    });
    if operation == "createStay" {
        return (Value::Null, stay);
    }
    let path = "/api/admin/population/stays";
    let saved = h.post(path, &h.admin().await, stay.clone()).await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.body);
    let id = stay["id"].clone();
    match operation {
        "updateStay" => {
            stay["updated_at"] = saved.body["updated_at"].clone();
            stay["name"] = "Bejo Santoso".into();
            (id, stay)
        }
        "listStays" => (Value::Null, json!({"filter": {"text": "Bejo"}})),
        "endStay" => (id, json!({"left_on": "2026-11-21"})),
        "voidStay" => (id, json!({"reason": "Salah catat"})),
        "printStayRegister" => (Value::Null, json!({"year": 2026})),
        _ => (id, json!({})),
    }
}

/// The Baseline is locked, and Wagiyem dies in the first month.
async fn november(h: &Harness, stored: &Stored) {
    h.ready_to_lock().await;
    let first = json!({"first_month": "2026-11-01"});
    let locked = h.post(BASELINE, &h.admin().await, first).await;
    assert_eq!(locked.status, StatusCode::NO_CONTENT, "{}", locked.body);
    record(h, "deaths", death(stored)).await;
}

/// As [`request`], for the operations on dated changes, once the Baseline is
/// locked.
async fn change_request(h: &Harness, operation: &str, stored: &Stored) -> (Value, Value) {
    let family = stored.form["id"].clone();
    match operation {
        "recordBirth" => (Value::Null, birth(stored)),
        "recordDeath" => (Value::Null, death(stored)),
        // The whole Family comes back to its card.
        "recordArrival" => {
            record(h, "departures", departure(stored)).await;
            let mut new = stored.form.clone();
            for member in new["members"].as_array_mut().unwrap() {
                member["citizenship"] = "wni".into();
            }
            let returning = [0, 1].map(|n| stored.form["members"][n]["id"].clone());
            let body = json!({
                "header": event(), "family": {"new": new}, "returning": returning,
            });
            (Value::Null, body)
        }
        "recordDeparture" => (Value::Null, departure(stored)),
        "moveFamilies" => (Value::Null, moving(stored, h.rt(1, 1).await)),
        "regroupFamilies" => (Value::Null, split(stored, h.rt(1, 1).await)),
        "listChanges" => {
            record(h, "births", birth(stored)).await;
            (Value::Null, json!({"filter": {"family_id": family}}))
        }
        "getChange" => (record(h, "births", birth(stored)).await, json!({})),
        "voidChange" => {
            let id = record(h, "moves", moving(stored, h.rt(1, 1).await)).await;
            (id, json!({"reason": "Salah catat"}))
        }
        _ => panic!("{operation} has no request here"),
    }
}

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

/// The three places that show the Audit Log's personal values.
const AUDITS: [&str; 3] = [
    "/api/admin/audit",
    "/api/admin/audit.csv",
    "/api/admin/dashboard",
];
/// What `correct_a_family` leaves in the log.
const PERSONAL: [&str; 3] = ["Wagiyem", "1983-07-15", "Jl. Melati 7"];

/// Save the example Family and correct it, so that the log holds personal
/// values, ahead of every sign-in: the dashboard lists five entries.
async fn correct_a_family(h: &Harness) {
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(h).await).await;
    let mut form = h.form(&admin, &saved["id"]).await;
    form["address"] = json!("Jl. Kenanga 2");
    form["members"][1]["name"] = json!("Wagiyah");
    form["members"][1]["birth_date"] = json!("1984-07-15");
    let path = format!("{FAMILIES}/{}", saved["id"].as_str().unwrap());
    let reply = h.put(&path, &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    sqlx::query("UPDATE audit_entries SET at = now() + interval '1 day' WHERE action = 'update'")
        .execute(&h.pool)
        .await
        .unwrap();
}

#[sqlx::test]
async fn the_audit_log_shows_people_only_where_the_population_screens_do(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    correct_a_family(&h).await;

    for (mode, shown) in [
        (ResidentData::Demo, true),
        (ResidentData::Off, false),
        // This database holds invented people.
        (ResidentData::Real, false),
    ] {
        let server = Harness::with_mode(pool.clone(), mode).await;
        let admin = server.admin().await;
        for path in AUDITS {
            let reply = server.get(path, &admin).await;
            assert_eq!(reply.status, StatusCode::OK, "{mode:?} {path}");
            let text = String::from_utf8(reply.bytes).unwrap();
            // The entry is there either way; only its values are not.
            assert!(text.contains("birth_date"), "{mode:?} {path}: {text}");
            for value in PERSONAL {
                assert_eq!(text.contains(value), shown, "{mode:?} {path} {value}");
            }
        }
    }
}

#[sqlx::test]
async fn the_audit_log_stays_shut_when_the_state_cannot_be_read(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    correct_a_family(&h).await;
    let admin = h.admin().await;
    sqlx::query("ALTER TABLE population_state RENAME TO population_state_away")
        .execute(&pool)
        .await
        .unwrap();
    for path in AUDITS {
        let reply = h.get(path, &admin).await;
        assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR, "{path}");
        let text = String::from_utf8(reply.bytes).unwrap();
        for value in PERSONAL {
            assert!(!text.contains(value), "{path} {value}");
        }
    }
}

#[sqlx::test]
async fn status_says_what_is_held_and_whether_it_is_locked(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let reader = h.session(&[Permission::ResidentRead]).await;

    // Before the first write there is no row, and nothing is locked.
    let reply = h.get(STATUS, &reader).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        reply.body,
        json!({"mode": "demo", "locked": false, "first_month": null, "can_undo": false})
    );
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");

    h.lock_baseline().await;
    let reply = h.get(STATUS, &reader).await;
    assert_eq!(
        reply.body,
        json!({"mode": "demo", "locked": true, "first_month": "2026-11-01", "can_undo": true})
    );

    let refused = begin_write(&mut pool.acquire().await.unwrap(), Mode::Demo).await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "conflict: population_locked"
    );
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
    sqlx::query("UPDATE population_state SET locked_at = now(), first_month = '2026-11-01'")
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

#[sqlx::test]
async fn full_numbers_come_only_from_a_reveal(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let operations = population_operations();
    for (method, path, id) in &operations {
        // Fresh for each, since some of them change it. As a replica the database
        // runs no triggers, which keep a locked Baseline and a Sent month.
        let mut tx = h.pool.begin().await.unwrap();
        for statement in [
            "SET LOCAL session_replication_role = replica",
            "DELETE FROM population_change_residents",
            "DELETE FROM population_change_families",
            "DELETE FROM population_changes",
            "UPDATE population_state
             SET locked_at = NULL, first_month = NULL, first_change_at = NULL",
            "DELETE FROM recap_prints",
            "DELETE FROM recap_people",
            "DELETE FROM recap_months",
            "DELETE FROM residents",
            "DELETE FROM families",
            "DELETE FROM temporary_stays",
        ] {
            sqlx::query(statement).execute(&mut *tx).await.unwrap();
        }
        tx.commit().await.unwrap();
        let today = h.clock.now_for_test();
        let input = family(&h).await;
        h.save(&admin, &input).await;
        let mut other = family(&h).await;
        other["card_number"] = Value::Null;
        other["members"] = json!([{"name": "Kartini", "sex": "female", "relationship": "head"}]);
        add(&mut other, child("Budi"));
        let stored = Stored {
            form: h.form(&admin, &input["id"]).await,
            other: h.save(&admin, &other).await,
        };

        let (target, body) = request(&h, id, &stored).await;
        let path = match target.as_str() {
            Some(target) => path.replace(&Uuid::nil().to_string(), target),
            None => path.clone(),
        };
        let body = (*method != Method::GET).then_some(body);
        // A session ends after 12 hours, and a month is closed after its end.
        let admin = h.admin().await;
        let reply = if IMPORTS.contains(&id.as_str()) {
            let file = import_fixture("prodeskel.xls");
            import_file(&h, &admin, &path, &file, None).await
        } else {
            h.call(method.clone(), &path, Some(&admin), body).await
        };
        // A refusal would prove nothing.
        assert!(reply.status.is_success(), "{id}: {}", reply.body);
        let answer = answer_of(&reply);
        let shown = [CARD, SUTRISNO, WAGIYEM]
            .iter()
            .any(|number| answer.contains(number));
        assert_eq!(
            shown,
            SHOWS_NUMBERS.contains(&id.as_str()),
            "{id}: {answer}"
        );
        assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store", "{id}");
        h.clock.advance(today - h.clock.now_for_test());
    }
}
