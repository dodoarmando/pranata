//! Temporary Stays and their register, B.4 (D-62, D-68, D-83, D-88, D-92).

mod common;
mod population_harness;

use axum::http::{StatusCode, header};
use common::{assert_golden, audit_line, audit_log, capture_logs};
use population_harness::{
    BASELINE, Harness, Reply, SUTRISNO, Session, assert_problem, family, invented_village,
    locked::{AUDIT_LOG, MONTHS, STAYS_TABLE, Village},
    office, prints, text_of,
};
use pranata::{
    access::Permission,
    population::figures::{figures, hamlet_names},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use uuid::Uuid;

const STAYS: &str = "/api/admin/population/stays";
/// The passport of [`hana`].
const PASSPORT: &str = "99P1234567";

/// A foreigner who visits someone, under a new id. Today is 25 November 2026.
fn hana() -> Value {
    json!({
        "id": Uuid::new_v4(),
        "name": "Hana Lee",
        "sex": "female",
        "identity_number": PASSPORT,
        "birth_place": "Busan",
        "birth_date": "1975-02-01",
        "occupation": "Peneliti",
        "nationality": "wna",
        "country_of_origin": "Korea Selatan",
        "from": "Pekanbaru",
        "purpose": "Penelitian",
        "host_name": "Sutrisno",
        "host_address": "Jl. Melati 7",
        "arrived_on": "2026-11-20",
        "notes": "Membawa surat izin",
    })
}

/// Somebody of whom only what is needed is known.
fn visitor(name: &str, arrived_on: &str) -> Value {
    json!({
        "id": Uuid::new_v4(), "name": name, "sex": "male", "age": 34, "nationality": "wni",
        "host_name": "Wagiyem", "arrived_on": arrived_on,
    })
}

fn path(stay: &Value) -> String {
    format!("{STAYS}/{}", stay["id"].as_str().unwrap())
}

/// Record a stay, which must be new, and answer with its `StayDetail`.
async fn record(h: &Harness, admin: &Session, stay: &Value) -> Value {
    let reply = h.post(STAYS, admin, stay.clone()).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    reply.body
}

/// `stay` with other values in some fields.
fn with(stay: &Value, fields: Value) -> Value {
    let (mut stay, Value::Object(fields)) = (stay.clone(), fields) else {
        panic!("not the fields of a stay");
    };
    stay.as_object_mut().unwrap().extend(fields);
    stay
}

async fn act(h: &Harness, admin: &Session, stay: &Value, action: &str, body: Value) -> Reply {
    h.post(&format!("{}/{action}", path(stay)), admin, body)
        .await
}

async fn done(h: &Harness, admin: &Session, stay: &Value, action: &str, body: Value) -> Value {
    let reply = act(h, admin, stay, action, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

async fn void(h: &Harness, admin: &Session, stay: &Value) -> Value {
    done(h, admin, stay, "void", json!({"reason": "Salah catat"})).await
}

async fn print(h: &Harness, session: &Session, year: i32) -> Reply {
    h.post(&format!("{STAYS}/print"), session, json!({"year": year}))
        .await
}

/// The names that a search finds, in its order.
async fn found(h: &Harness, admin: &Session, filter: Value) -> Vec<String> {
    let body = json!({"filter": filter});
    let reply = h.post(&format!("{STAYS}/search"), admin, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let stays = reply.body["stays"].as_array().unwrap();
    assert_eq!(reply.body["total"], stays.len());
    stays
        .iter()
        .map(|stay| stay["name"].as_str().unwrap().to_owned())
        .collect()
}

/// The field errors of a refusal.
fn errors(reply: &Reply) -> Vec<(String, String)> {
    assert_problem(reply, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let text = |error: &Value, key: &str| error[key].as_str().unwrap().to_owned();
    reply.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| (text(error, "field"), text(error, "code")))
        .collect()
}

#[sqlx::test]
async fn a_repeated_save_is_one_stay(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    let stay = hana();
    // The answer to the first one was lost, or both are on their way.
    let (one, two) = tokio::join!(
        h.post(STAYS, &admin, stay.clone()),
        h.post(STAYS, &admin, stay.clone())
    );
    let mut statuses = [one.status, two.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(one.body, two.body);

    let other = with(&stay, json!({"name": "Hana Li"}));
    let reply = h.post(STAYS, &admin, other).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");

    // It is answered with what became of the stay.
    done(&h, &admin, &stay, "end", json!({"left_on": "2026-11-24"})).await;
    let reply = h.post(STAYS, &admin, stay.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["left_on"], "2026-11-24");

    let id = stay["id"].as_str().unwrap();
    assert_eq!(
        audit_log(&pool).await[1..],
        [
            audit_line("create", "temporary_stay", id, &[]),
            audit_line("update", "temporary_stay", id, &["left_on"]),
        ]
    );
    assert_eq!(found(&h, &admin, json!({})).await, ["Hana Lee"]);
}

#[sqlx::test]
async fn a_stay_is_answered_with_everything_but_the_identity_number(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let stay = hana();
    let saved = record(&h, &admin, &stay).await;
    let mut expected = stay.clone();
    expected.as_object_mut().unwrap().remove("identity_number");
    for (field, value) in [
        ("identity_number_masked", json!("99P123••••")),
        ("age", Value::Null),
        ("left_on", Value::Null),
        ("voided", Value::Null),
        ("updated_at", saved["updated_at"].clone()),
    ] {
        expected[field] = value;
    }
    assert_eq!(saved, expected);
    let reply = h.get(&path(&stay), &admin).await;
    assert_eq!(reply.body, expected);

    let nobody = format!("{STAYS}/{}", Uuid::new_v4());
    for path in [nobody, format!("{STAYS}/siapa")] {
        let reply = h.get(&path, &admin).await;
        assert_problem(&reply, StatusCode::NOT_FOUND, "stay_not_found");
    }
}

#[sqlx::test]
async fn the_identity_number_is_shown_only_when_it_is_asked_for(pool: PgPool) {
    let logs = capture_logs();
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    for (typed, stored, masked) in [
        (PASSPORT, PASSPORT, "99P123••••"),
        (" 99p 765 4321 ", "99P7654321", "99P765••••"),
        (SUTRISNO, SUTRISNO, "999999••••••••••"),
        // The first six would be the whole number.
        ("99X45", "99X45", "99•••"),
        ("99X456", "99X456", "99••••"),
        ("99X4567", "99X4567", "99X456•"),
    ] {
        let stay = with(&hana(), json!({"identity_number": typed}));
        let mut answers = vec![record(&h, &admin, &stay).await];
        let search = json!({"filter": {}});
        let list = h.post(&format!("{STAYS}/search"), &admin, search).await;
        answers.push(h.get(&path(&stay), &admin).await.body);
        // Another number is recorded as changed, without either.
        let changed = with(
            &stay,
            json!({"updated_at": answers[0]["updated_at"], "identity_number": "99Z000111"}),
        );
        let reply = h.put(&path(&stay), &admin, changed.clone()).await;
        assert_eq!(reply.body["identity_number_masked"], "99Z000•••");
        let back = with(
            &stay,
            json!({"updated_at": reply.body["updated_at"], "identity_number": typed}),
        );
        answers.push(h.put(&path(&stay), &admin, back).await.body);
        let left = json!({"left_on": "2026-11-21"});
        answers.push(done(&h, &admin, &stay, "end", left).await);

        let revealed = done(&h, &admin, &stay, "reveal", json!({})).await;
        assert_eq!(revealed, json!({"identity_number": stored}));
        assert!(text_of(&print(&h, &admin, 2026).await).contains(stored));

        answers.push(void(&h, &admin, &stay).await);
        for answer in &answers {
            assert_eq!(answer["identity_number_masked"], masked, "{answer}");
            assert!(!answer.to_string().contains(stored), "{answer}");
        }
        assert!(!list.body.to_string().contains(stored), "{}", list.body);
        let audited: String =
            sqlx::query_scalar("SELECT string_agg(e::text, ' ') FROM audit_entries e")
                .fetch_one(&pool)
                .await
                .unwrap();
        for number in [typed, stored, "99Z000111"] {
            assert!(!audited.contains(number), "{number}: {audited}");
            assert!(!logs.text().contains(number), "{number}");
        }
    }
    // Whoever has none.
    let nameless = with(&hana(), json!({"identity_number": null}));
    let saved = record(&h, &admin, &nameless).await;
    assert_eq!(saved["identity_number_masked"], Value::Null);
}

#[sqlx::test]
async fn a_reveal_needs_its_permission_and_leaves_an_entry(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    let stay = hana();
    record(&h, &admin, &stay).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let reply = act(&h, &reader, &stay, "reveal", json!({})).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "permission_denied");
    let holder = h.session(&[Permission::ResidentSensitive]).await;
    done(&h, &holder, &stay, "reveal", json!({})).await;
    let id = stay["id"].as_str().unwrap();
    assert_eq!(
        audit_log(&pool).await[2..],
        [audit_line("reveal", "temporary_stay", id, &[])]
    );
}

#[sqlx::test]
async fn what_is_wrong_in_the_form_is_refused(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    for (fields, field, code) in [
        // Exactly one of birth date and age.
        (json!({"age": 51}), "birth_date", "birth_date_or_age"),
        (
            json!({"birth_date": null}),
            "birth_date",
            "birth_date_or_age",
        ),
        (json!({"birth_date": null, "age": 151}), "age", "invalid"),
        (json!({"birth_date": null, "age": -1}), "age", "invalid"),
        (json!({"birth_date": "1975-02-30"}), "birth_date", "invalid"),
        (
            json!({"birth_date": "2026-11-26"}),
            "birth_date",
            "birth_date_future",
        ),
        // Not born when they came.
        (json!({"birth_date": "2026-11-21"}), "birth_date", "invalid"),
        (
            json!({"arrived_on": "2026-11-26"}),
            "arrived_on",
            "date_in_future",
        ),
        (json!({"arrived_on": "1026-11-20"}), "arrived_on", "invalid"),
        (
            json!({"left_on": "2026-11-26"}),
            "left_on",
            "date_in_future",
        ),
        (
            json!({"left_on": "2026-11-19"}),
            "left_on",
            "left_before_arrival",
        ),
        (json!({"name": " "}), "name", "required"),
        (json!({"host_name": " "}), "host_name", "required"),
        (
            json!({"country_of_origin": null}),
            "country_of_origin",
            "required",
        ),
        (
            json!({"nationality": "wni"}),
            "country_of_origin",
            "invalid",
        ),
        (
            json!({"identity_number": "99X4"}),
            "identity_number",
            "identity_format",
        ),
        (
            json!({"identity_number": "99X45678901234567890A"}),
            "identity_number",
            "identity_format",
        ),
        (
            json!({"identity_number": "99-1234567"}),
            "identity_number",
            "identity_format",
        ),
        (
            json!({"identity_number": "99É1234567"}),
            "identity_number",
            "identity_format",
        ),
        (json!({"name": "a".repeat(101)}), "name", "text_too_long"),
        (
            json!({"birth_place": "a".repeat(101)}),
            "birth_place",
            "text_too_long",
        ),
        (
            json!({"occupation": "a".repeat(101)}),
            "occupation",
            "text_too_long",
        ),
        (
            json!({"country_of_origin": "a".repeat(101)}),
            "country_of_origin",
            "text_too_long",
        ),
        (json!({"from": "a".repeat(201)}), "from", "text_too_long"),
        (
            json!({"purpose": "a".repeat(201)}),
            "purpose",
            "text_too_long",
        ),
        (
            json!({"host_name": "a".repeat(101)}),
            "host_name",
            "text_too_long",
        ),
        (
            json!({"host_address": "a".repeat(201)}),
            "host_address",
            "text_too_long",
        ),
        (json!({"notes": "a".repeat(501)}), "notes", "text_too_long"),
        // It would be shown and printed unmasked.
        (
            json!({"notes": format!("NIK {SUTRISNO}")}),
            "notes",
            "number_in_text",
        ),
    ] {
        let reply = h.post(STAYS, &admin, with(&hana(), fields.clone())).await;
        let expected = [(field.to_owned(), code.to_owned())];
        assert_eq!(errors(&reply), expected, "{fields}");
    }
    let reply = h
        .post(STAYS, &admin, with(&hana(), json!({"nik": SUTRISNO})))
        .await;
    assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");
    assert_eq!(audit_log(&pool).await[1..], []);

    // The edges, at once: born, come and gone today, and the oldest of all.
    let today = json!({"birth_date": "2026-11-25", "arrived_on": "2026-11-25",
                       "left_on": "2026-11-25"});
    record(&h, &admin, &with(&hana(), today)).await;
    record(
        &h,
        &admin,
        &with(&visitor("Mbah Karso", "2026-11-25"), json!({"age": 150})),
    )
    .await;
}

#[sqlx::test]
async fn a_correction_replaces_the_stay_as_it_was_read(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    let stay = hana();
    let saved = record(&h, &admin, &stay).await;
    let form = with(&stay, json!({"updated_at": saved["updated_at"]}));

    // Nothing changed, so nothing is written.
    let same = h.put(&path(&stay), &admin, form.clone()).await;
    assert_eq!((same.status, &same.body), (StatusCode::OK, &saved));

    let corrected = with(
        &form,
        json!({"name": "Hana Li", "birth_date": null, "age": 51, "left_on": "2026-11-22"}),
    );
    let reply = h.put(&path(&stay), &admin, corrected.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    for (field, value) in [
        ("name", json!("Hana Li")),
        ("birth_date", Value::Null),
        ("age", json!(51)),
        ("left_on", json!("2026-11-22")),
        ("host_name", json!("Sutrisno")),
    ] {
        assert_eq!(reply.body[field], value, "{field}");
    }

    // From an older copy.
    let stale = h.put(&path(&stay), &admin, corrected).await;
    assert_problem(&stale, StatusCode::CONFLICT, "stale_write");
    // She is still here after all.
    let still = with(
        &form,
        json!({"updated_at": reply.body["updated_at"], "left_on": null}),
    );
    let reply = h.put(&path(&stay), &admin, still).await;
    assert_eq!(reply.body["left_on"], Value::Null);
    assert_eq!(
        found(&h, &admin, json!({"still_here": true})).await.len(),
        1
    );

    let wrong = with(&form, json!({"updated_at": null, "id": Uuid::new_v4()}));
    let reply = h.put(&path(&stay), &admin, wrong).await;
    assert_eq!(
        errors(&reply),
        [("id", "invalid"), ("updated_at", "required")]
            .map(|(field, code)| (field.to_owned(), code.to_owned()))
    );
    let reply = h
        .put(
            &format!("{STAYS}/{}", Uuid::nil()),
            &admin,
            with(&form, json!({"id": Uuid::nil()})),
        )
        .await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "stay_not_found");

    let id = stay["id"].as_str().unwrap();
    let fields = ["age", "birth_date", "left_on", "name"];
    assert_eq!(
        audit_log(&pool).await[1..],
        [
            audit_line("create", "temporary_stay", id, &[]),
            audit_line("update", "temporary_stay", id, &fields),
            audit_line("update", "temporary_stay", id, &fields),
        ]
    );
    // Every value is marked as personal.
    let plain: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_entries e, jsonb_array_elements(e.changes) c
         WHERE e.object_type = 'temporary_stay' AND c ->> 'sensitive' IS DISTINCT FROM 'true'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(plain, 0);
}

#[sqlx::test]
async fn a_stay_is_ended_once(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let stay = hana();
    let saved = record(&h, &admin, &stay).await;
    for (left_on, code) in [
        ("2026-11-26", "date_in_future"),
        ("2026-11-19", "left_before_arrival"),
    ] {
        let reply = act(&h, &admin, &stay, "end", json!({"left_on": left_on})).await;
        assert_eq!(errors(&reply), [("left_on".to_owned(), code.to_owned())]);
    }
    let ended = done(&h, &admin, &stay, "end", json!({"left_on": "2026-11-20"})).await;
    assert_eq!(ended["left_on"], "2026-11-20");
    assert_ne!(ended["updated_at"], saved["updated_at"]);
    let again = act(&h, &admin, &stay, "end", json!({"left_on": "2026-11-21"})).await;
    assert_problem(&again, StatusCode::CONFLICT, "stay_ended");
}

#[sqlx::test]
async fn a_voided_stay_is_in_no_register_and_stays_as_it_was(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    let stay = hana();
    let saved = record(&h, &admin, &stay).await;
    record(&h, &admin, &visitor("Bejo", "2026-11-21")).await;
    for (reason, code) in [
        (" ".to_owned(), "required"),
        ("a".repeat(501), "text_too_long"),
        (SUTRISNO.to_owned(), "number_in_text"),
    ] {
        let reply = act(&h, &admin, &stay, "void", json!({"reason": reason})).await;
        assert_eq!(errors(&reply), [("reason".to_owned(), code.to_owned())]);
    }
    let voided = void(&h, &admin, &stay).await;
    assert_eq!(voided["voided"]["reason"], "Salah catat");

    let form = with(&stay, json!({"updated_at": voided["updated_at"]}));
    let older = with(&stay, json!({"updated_at": saved["updated_at"]}));
    for reply in [
        h.put(&path(&stay), &admin, form).await,
        h.put(&path(&stay), &admin, older).await,
        act(&h, &admin, &stay, "end", json!({"left_on": "2026-11-24"})).await,
        act(&h, &admin, &stay, "void", json!({"reason": "Lagi"})).await,
    ] {
        assert_problem(&reply, StatusCode::CONFLICT, "already_voided");
    }
    assert_eq!(h.get(&path(&stay), &admin).await.body, voided);

    let text = text_of(&print(&h, &admin, 2026).await);
    assert!(!text.contains("Hana Lee"), "{text}");
    assert!(text.contains("1 Bejo"), "{text}");
    // The list still tells of it, but nobody is here because of it.
    assert_eq!(found(&h, &admin, json!({})).await, ["Bejo", "Hana Lee"]);
    let here = json!({"still_here": true});
    assert_eq!(found(&h, &admin, here).await, ["Bejo"]);
    let audited: String =
        sqlx::query_scalar("SELECT string_agg(e::text, ' ') FROM audit_entries e")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(!audited.contains("Salah catat"), "{audited}");
}

#[sqlx::test]
async fn the_list_is_searched_by_name_year_and_who_is_here(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let gone = with(
        &visitor("Sri Wahyuni", "2025-12-31"),
        json!({"left_on": "2026-01-02"}),
    );
    for stay in [
        visitor("Bejo", "2026-01-01"),
        gone,
        visitor("Sri Wahyuningsih", "2026-11-25"),
        visitor("Tarno", "2026-11-25"),
    ] {
        record(&h, &admin, &stay).await;
    }
    for (filter, names) in [
        // The latest arrival first, then the last one recorded.
        (
            json!({}),
            vec!["Tarno", "Sri Wahyuningsih", "Bejo", "Sri Wahyuni"],
        ),
        (
            json!({"year": 2026}),
            vec!["Tarno", "Sri Wahyuningsih", "Bejo"],
        ),
        (json!({"year": 2025}), vec!["Sri Wahyuni"]),
        (
            json!({"still_here": true}),
            vec!["Tarno", "Sri Wahyuningsih", "Bejo"],
        ),
        // With a small typo, the best match first.
        (
            json!({"text": "sri wahyuni"}),
            vec!["Sri Wahyuni", "Sri Wahyuningsih"],
        ),
        (
            json!({"text": "wahyunni", "year": 2025}),
            vec!["Sri Wahyuni"],
        ),
        (json!({"text": "arn"}), vec!["Tarno"]),
        (json!({"text": "%"}), vec![]),
        (
            json!({"text": "\u{0}"}),
            vec!["Tarno", "Sri Wahyuningsih", "Bejo", "Sri Wahyuni"],
        ),
        // A number is nobody's name.
        (json!({"text": SUTRISNO}), vec![]),
    ] {
        assert_eq!(found(&h, &admin, filter.clone()).await, names, "{filter}");
    }
    let search = format!("{STAYS}/search");
    let reply = h
        .post(&search, &admin, json!({"filter": {}, "page": 2}))
        .await;
    assert_eq!(reply.body, json!({"total": 4, "stays": []}));
    for (body, field, code) in [
        (json!({"filter": {}, "page": 0}), "page", "invalid"),
        (json!({"filter": {"year": 1899}}), "year", "invalid"),
        (json!({"filter": {"year": 2027}}), "year", "invalid"),
        (
            json!({"filter": {"text": "a".repeat(101)}}),
            "text",
            "text_too_long",
        ),
    ] {
        let reply = h.post(&search, &admin, body.clone()).await;
        assert_eq!(
            errors(&reply),
            [(field.to_owned(), code.to_owned())],
            "{body}"
        );
    }
}

/// The list and the register, over more stays than a page of the list has.
#[sqlx::test]
async fn a_long_list_comes_in_pages(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for number in 1..=51 {
        record(
            &h,
            &admin,
            &visitor(&format!("Tamu {number:02}"), "2026-11-25"),
        )
        .await;
    }
    let search = format!("{STAYS}/search");
    let names = async |page: usize| -> Vec<String> {
        let body = json!({"filter": {}, "page": page});
        let reply = h.post(&search, &admin, body).await;
        assert_eq!(reply.body["total"], 51);
        let stays = reply.body["stays"].as_array().unwrap().iter();
        stays
            .map(|stay| stay["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let first = names(1).await;
    assert_eq!((first.len(), first[0].as_str()), (50, "Tamu 51"));
    assert_eq!(names(2).await, ["Tamu 01"]);
}

/// Everything that counts the Village's people, as it stands.
async fn counts(v: &Village) -> Value {
    let mut answers = Vec::new();
    for path in [
        "/api/admin/population/status",
        "/api/admin/population/progress",
        &format!("{BASELINE}/check"),
        MONTHS,
        &format!("{MONTHS}/2026-11"),
    ] {
        let reply = v.h.get(path, &v.admin).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
        answers.push(reply.body);
    }
    let months = v.months().await;
    let mut conn = v.h.pool.acquire().await.unwrap();
    let names = hamlet_names(&mut conn).await.unwrap();
    let people = &months.last().unwrap().people;
    let figures = figures(&mut conn, people, v.today(), names).await.unwrap();
    answers.push(serde_json::to_value(figures).unwrap());
    let mut tables = v.digests().await;
    // Where a stay may leave something.
    tables.remove(STAYS_TABLE).unwrap();
    tables.remove(AUDIT_LOG).unwrap();
    answers.push(json!(tables));
    answers.into()
}

#[sqlx::test]
async fn a_stay_never_counts(pool: PgPool) {
    let v = Village::new(pool).await;
    let before = counts(&v).await;
    let stay = hana();
    record(&v.h, &v.admin, &stay).await;
    record(&v.h, &v.admin, &visitor("Bejo", "2026-11-02")).await;
    assert_eq!(counts(&v).await, before);
    v.agrees().await;
    done(
        &v.h,
        &v.admin,
        &stay,
        "end",
        json!({"left_on": "2026-11-24"}),
    )
    .await;
    void(&v.h, &v.admin, &stay).await;
    assert_eq!(counts(&v).await, before);
    // Not even as a change after the lock, which would end its undo.
    assert_eq!(before[0]["can_undo"], true);
}

#[sqlx::test]
async fn stays_are_recorded_before_and_after_the_lock(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let progress = async || {
        let reply = h.get("/api/admin/population/progress", &admin).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    };
    // The first write of all, with a host whom nobody recorded.
    let nothing = progress().await;
    let early = with(&hana(), json!({"host_name": "Pondok Contoh"}));
    record(&h, &admin, &early).await;
    assert_eq!(progress().await, nothing);
    h.save(&admin, &family(&h).await).await;
    let counted = progress().await;
    done(&h, &admin, &early, "end", json!({"left_on": "2026-11-24"})).await;
    assert_eq!(progress().await, counted);

    h.lock_baseline().await;
    void(&h, &admin, &early).await;
    let late = visitor("Bejo", "2026-11-21");
    let saved = record(&h, &admin, &late).await;
    let form = with(&late, json!({"updated_at": saved["updated_at"], "age": 35}));
    let reply = h.put(&path(&late), &admin, form).await;
    assert_eq!(reply.body["age"], 35, "{}", reply.body);
    done(&h, &admin, &late, "end", json!({"left_on": "2026-11-24"})).await;
}

#[sqlx::test]
async fn the_stay_register_reads_like_the_form(pool: PgPool) {
    let h = Harness::new(pool).await;
    invented_village(&h).await;
    office(&h).await;
    let admin = h.admin().await;
    let budi = json!({
        "id": Uuid::new_v4(), "name": "Budi Santoso", "sex": "male",
        "identity_number": "9999991203800009", "birth_place": "Dumai", "age": 34,
        "nationality": "wni", "from": "Dumai", "purpose": "Mengunjungi\nkeluarga",
        "host_name": "Wagiyem", "arrived_on": "2026-01-01", "left_on": "2026-01-09",
    });
    for stay in [
        hana(),
        budi,
        // On the same day, recorded later; and of the year before.
        visitor("Tarno", "2026-01-01"),
        with(
            &visitor("Lama", "2025-12-31"),
            json!({"left_on": "2026-02-01"}),
        ),
    ] {
        record(&h, &admin, &stay).await;
    }
    void(
        &h,
        &admin,
        &record(&h, &admin, &visitor("Keliru", "2026-05-05")).await,
    )
    .await;

    let reply = print(&h, &admin, 2026).await;
    let text = text_of(&reply);
    assert_eq!(reply.headers[header::CONTENT_TYPE], "application/pdf");
    assert_eq!(reply.headers[header::CACHE_CONTROL], "no-store");
    assert_eq!(
        reply.headers[header::CONTENT_DISPOSITION],
        "inline; filename=\"buku-penduduk-sementara-2026.pdf\""
    );
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "Buku Penduduk Sementara",
        "Tahun 2026",
        "1 2 3 4 5 6 7 8 9 10 11 12 13 14 15",
        "1 Budi Santoso L 9999991203800009 Dumai, 34 tahun - WNI Dumai Mengunjungi keluarga \
         Wagiyem 01-01-2026 09-01-2026",
        "2 Tarno L 34 tahun - WNI Wagiyem 01-01-2026",
        "3 Hana Lee P 99P1234567 Busan, 01-02-1975 Peneliti Korea Selatan Pekanbaru Penelitian \
         Sutrisno, Jl. Melati 7 20-11-2026 Membawa surat izin",
        "Sri Contohwati",
        "Bagus Teladan",
    ] {
        assert!(line.contains(expected), "{expected} is missing: {line}");
    }
    for absent in ["Lama", "Keliru", "KONSEP"] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
    assert_golden("stays", &reply.bytes);

    // Each year has its own numbers.
    let text = text_of(&print(&h, &admin, 2025).await);
    assert!(text.contains("1 Lama"), "{text}");
    let text = text_of(&print(&h, &admin, 2024).await);
    assert!(text.contains("Nihil"), "{text}");
}

#[sqlx::test]
async fn the_stay_register_is_printed_as_it_was_asked_for(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    // Who arrived first is first; a voided stay is not on the paper.
    let later = record(&h, &admin, &visitor("Tarno", "2026-11-22")).await;
    let earlier = record(&h, &admin, &visitor("Bejo", "2026-11-21")).await;
    let voided = visitor("Sri Wahyuni", "2026-11-20");
    record(&h, &admin, &voided).await;
    void(&h, &admin, &voided).await;
    let on_paper = [&earlier["id"], &later["id"]];
    let print = format!("{STAYS}/print");
    let reply = h
        .post(
            &print,
            &admin,
            json!({"year": 2026, "signed": {"paper": "a4"}}),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let signed = json!({"year": 2026, "signed": {"secretary": Uuid::nil()}});
    let reply = h.post(&print, &admin, signed).await;
    assert_problem(&reply, StatusCode::UNPROCESSABLE_ENTITY, "signer_inactive");
    for year in [1899, 2027] {
        let reply = h.post(&print, &admin, json!({"year": year})).await;
        assert_eq!(errors(&reply), [("year".to_owned(), "invalid".to_owned())]);
    }
    let extra = json!({"year": 2026, "paper": "a4"});
    let reply = h.post(&print, &admin, extra).await;
    assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");

    let full = json!({"field": "full_numbers", "before": null, "after": true});
    let year = json!({"field": "year", "before": null, "after": 2026});
    let stays = json!({"field": "stay_ids", "before": null, "after": on_paper});
    let entry = (
        "stay_register".to_owned(),
        "Printed a Temporary Stay Register".to_owned(),
        json!([year, stays, full]),
        vec![],
    );
    assert_eq!(prints(&h).await, [entry]);
}

#[sqlx::test]
async fn the_stay_register_needs_the_numbers_permission_and_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let reply = print(&h, &reader, 2026).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "permission_denied");
    let holder = h.session(&[Permission::ResidentSensitive]).await;
    h.clock.advance(Duration::minutes(11));
    let reply = print(&h, &holder, 2026).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "sudo_required");
    assert_eq!(prints(&h).await, []);
}

/// Before the lock too.
#[sqlx::test]
async fn the_app_cannot_delete_a_stay(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    record(&h, &h.admin().await, &hana()).await;
    for statement in ["DELETE FROM temporary_stays", "TRUNCATE temporary_stays"] {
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
}

/// Two screens act on one stay at once. A departure is recorded at most once,
/// and a voided stay never changes afterwards.
#[sqlx::test]
async fn two_at_once_leave_one_stay(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    for _ in 0..5 {
        let stay = hana();
        let saved = record(&h, &admin, &stay).await;
        let form = with(
            &stay,
            json!({"updated_at": saved["updated_at"], "name": "Hana Li"}),
        );
        let corrected_to = path(&stay);
        let (updated, voided) = tokio::join!(
            h.put(&corrected_to, &admin, form),
            act(&h, &admin, &stay, "void", json!({"reason": "Salah catat"}))
        );
        assert_eq!(voided.status, StatusCode::OK, "{}", voided.body);
        let name = if updated.status == StatusCode::OK {
            "Hana Li"
        } else {
            assert_problem(&updated, StatusCode::CONFLICT, "already_voided");
            "Hana Lee"
        };
        // What the void answered is what stays.
        assert_eq!(voided.body["name"], name);
        assert_eq!(h.get(&path(&stay), &admin).await.body, voided.body);

        let stay = hana();
        record(&h, &admin, &stay).await;
        let (one, two) = tokio::join!(
            act(&h, &admin, &stay, "end", json!({"left_on": "2026-11-22"})),
            act(&h, &admin, &stay, "end", json!({"left_on": "2026-11-23"}))
        );
        let (won, lost) = if one.status == StatusCode::OK {
            (one, two)
        } else {
            (two, one)
        };
        assert_eq!(won.status, StatusCode::OK, "{}", won.body);
        assert_problem(&lost, StatusCode::CONFLICT, "stay_ended");
        assert_eq!(h.get(&path(&stay), &admin).await.body, won.body);
    }
}
