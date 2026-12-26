mod common;
mod population_harness;

use axum::http::StatusCode;
use population_harness::{
    CARD, Harness, Reply, SUTRISNO, Session, WAGIYEM, add, assert_problem, child, family,
};
use pranata::{
    access::Permission,
    population::search::{FamilyFilter, ResidentFilter, matching, matching_families},
};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use time::Duration;
use uuid::Uuid;

const RESIDENTS: &str = "/api/admin/population/residents/search";
const FAMILIES: &str = "/api/admin/population/families/search";
const NOBODY: [&str; 0] = [];

async fn search(h: &Harness, session: &Session, path: &str, body: Value) -> Value {
    let reply = h.post(path, session, body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body
}

/// The names found with `filter`, in the order of the answer.
async fn people(h: &Harness, session: &Session, filter: Value) -> Vec<String> {
    let body = search(h, session, RESIDENTS, json!({"filter": filter})).await;
    names(&body, "residents", "name")
}

/// The heads of the Families found with `filter`, in the order of the answer.
async fn heads(h: &Harness, session: &Session, filter: Value) -> Vec<String> {
    let body = search(h, session, FAMILIES, json!({"filter": filter})).await;
    names(&body, "families", "head_name")
}

fn names(body: &Value, list: &str, name: &str) -> Vec<String> {
    let rows = body[list].as_array().unwrap();
    assert_eq!(body["total"], json!(rows.len()), "{body}");
    rows.iter()
        .map(|row| row[name].as_str().unwrap_or("(nobody)").to_owned())
        .collect()
}

/// A Family of one at an RT, with `fields` set on its head.
async fn single(
    h: &Harness,
    session: &Session,
    (rw, rt): (i16, i16),
    name: &str,
    fields: Value,
) -> Value {
    let mut head = json!({"name": name, "sex": "male", "relationship": "head"});
    for (field, value) in fields.as_object().unwrap() {
        head[field] = value.clone();
    }
    let input = json!({
        "id": Uuid::new_v4(), "rt_id": h.rt(rw, rt).await, "members": [head],
    });
    h.save(session, &input).await
}

/// The example Family with every field of Sutrisno known, a child, and in
/// Hamlet Melati Kartini, of whom only a little is known.
async fn village(h: &Harness, session: &Session) -> (Value, Value) {
    let mut example = family(h).await;
    for (field, value) in [
        ("religion", json!("islam")),
        ("education", json!("primary")),
        ("occupation", json!(9)),
        ("marital_status", json!("married")),
        ("citizenship", json!("wni")),
    ] {
        example["members"][0][field] = value;
    }
    add(&mut example, child("Budi Utomo"));
    let example = h.save(session, &example).await;
    let other = single(
        h,
        session,
        (2, 1),
        "Kartini",
        // Her NIK says 13 March 1980 and a man.
        json!({
            "sex": "female", "birth_date": "1980-03-14", "nik": "9999991303800009",
            "religion": "hindu", "citizenship": "wna",
        }),
    )
    .await;
    (example, other)
}

#[sqlx::test]
async fn a_name_is_found_with_capitals_and_a_typo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    village(&h, &admin).await;
    for text in ["sutrsno", "SUTRISNO", "  Sutrisno ", "Sútrisno", "tris"] {
        assert_eq!(
            people(&h, &admin, json!({"text": text})).await,
            ["Sutrisno"],
            "{text}"
        );
    }
    assert_eq!(
        people(&h, &admin, json!({"text": "utomo budi"})).await,
        ["Budi Utomo"]
    );
    assert_eq!(people(&h, &admin, json!({"text": "Ponirin"})).await, NOBODY);
    // An empty box asks for everyone, by name.
    for filter in [json!({}), json!({"text": "  "}), json!({"text": null})] {
        assert_eq!(
            people(&h, &admin, filter).await,
            ["Budi Utomo", "Kartini", "Sutrisno", "Wagiyem"]
        );
    }
}

#[sqlx::test]
async fn the_best_match_comes_first_and_then_the_name(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for name in ["Sutrisna", "Zaki Sutrisno", "Adi Sutrisno", "Bambang"] {
        single(&h, &admin, (1, 1), name, json!({})).await;
    }
    assert_eq!(
        people(&h, &admin, json!({"text": "sutrisno"})).await,
        ["Adi Sutrisno", "Zaki Sutrisno", "Sutrisna"]
    );
}

#[sqlx::test]
async fn a_number_matches_only_when_it_is_complete(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    village(&h, &admin).await;
    let whole = ["Budi Utomo", "Sutrisno", "Wagiyem"];

    assert_eq!(
        people(&h, &admin, json!({"text": SUTRISNO})).await,
        ["Sutrisno"]
    );
    assert_eq!(people(&h, &admin, json!({"text": CARD})).await, whole);
    // However its digits stand in groups.
    for text in [
        " 9999 9912 0380 0001 ",
        "9999.9912.0380.0001",
        "999999-120380-0001",
    ] {
        assert_eq!(
            people(&h, &admin, json!({"text": text})).await,
            ["Sutrisno"],
            "{text}"
        );
    }
    for number in [SUTRISNO, CARD] {
        assert_eq!(
            heads(&h, &admin, json!({"text": number})).await,
            ["Sutrisno"]
        );
        for part in [&number[..15], &number[1..], &number[..6], &number[12..]] {
            let filter = json!({"text": part});
            assert_eq!(people(&h, &admin, filter.clone()).await, NOBODY, "{part}");
            assert_eq!(heads(&h, &admin, filter).await, NOBODY, "{part}");
        }
    }
}

#[sqlx::test]
async fn a_sign_in_the_text_is_a_letter(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    village(&h, &admin).await;
    for text in ["%", "_", "\\", "S%o", "S%no", "'"] {
        let filter = json!({"text": text});
        assert_eq!(people(&h, &admin, filter.clone()).await, NOBODY, "{text}");
        assert_eq!(heads(&h, &admin, filter).await, NOBODY, "{text}");
    }
    single(&h, &admin, (1, 1), "Nur'aini_#2 50%", json!({})).await;
    for text in ["%", "_", "'", "i_#2", "50%"] {
        let filter = json!({"text": text});
        let found = ["Nur'aini_#2 50%"];
        assert_eq!(people(&h, &admin, filter.clone()).await, found, "{text}");
        assert_eq!(heads(&h, &admin, filter).await, found, "{text}");
    }
}

#[sqlx::test]
async fn each_filter_narrows_the_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, other) = village(&h, &admin).await;
    let place = &example["place"];
    let everyone_there = ["Budi Utomo", "Sutrisno", "Wagiyem"];

    let cases: Vec<(Value, &[&str])> = vec![
        (json!({"hamlet_id": place["hamlet_id"]}), &everyone_there),
        (json!({"rw_id": place["rw_id"]}), &everyone_there),
        (json!({"rt_id": place["rt_id"]}), &everyone_there),
        (json!({"rt_id": other["place"]["rt_id"]}), &["Kartini"]),
        (json!({"rt_id": h.rt(1, 1).await}), &[]),
        (json!({"sex": "female"}), &["Kartini", "Wagiyem"]),
        // 46, 46 and 43 today; nobody knows how old Budi is.
        (json!({"age_from": 44}), &["Kartini", "Sutrisno"]),
        (json!({"age_to": 43}), &["Wagiyem"]),
        (json!({"age_from": 43, "age_to": 43}), &["Wagiyem"]),
        (json!({"religion": "hindu"}), &["Kartini"]),
        (json!({"education": "primary"}), &["Sutrisno"]),
        (json!({"occupation": 9}), &["Sutrisno"]),
        (json!({"marital_status": "married"}), &["Sutrisno"]),
        (json!({"citizenship": "wna"}), &["Kartini"]),
        (json!({"relationship": "child"}), &["Budi Utomo"]),
        (json!({"nik": "missing"}), &["Budi Utomo"]),
        (json!({"nik": "mismatch"}), &["Kartini"]),
        (json!({"state": "left"}), &[]),
        (
            json!({"rw_id": place["rw_id"], "sex": "male", "age_from": 17}),
            &["Sutrisno"],
        ),
        (
            json!({"text": "kartini", "hamlet_id": place["hamlet_id"]}),
            &[],
        ),
    ];
    for (filter, expected) in cases {
        assert_eq!(
            people(&h, &admin, filter.clone()).await,
            expected,
            "{filter}"
        );
    }
}

#[sqlx::test]
async fn who_died_or_left_is_found_only_when_asked_for(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    village(&h, &admin).await;
    // Only R2-C can record it.
    for (name, state) in [("Wagiyem", "died"), ("Budi Utomo", "left")] {
        sqlx::query("UPDATE residents SET state = $2 WHERE name = $1")
            .bind(name)
            .bind(state)
            .execute(&h.pool)
            .await
            .unwrap();
        assert_eq!(people(&h, &admin, json!({"text": name})).await, NOBODY);
        let filter = json!({"state": state});
        assert_eq!(people(&h, &admin, filter).await, [name]);
        assert_eq!(heads(&h, &admin, json!({"text": name})).await, NOBODY);
    }
}

/// The day begins with the Village's midnight, seven hours before UTC's.
#[sqlx::test]
async fn age_is_counted_on_the_villages_today(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    single(
        &h,
        &admin,
        (1, 1),
        "Joko",
        json!({"birth_date": "2008-11-26"}),
    )
    .await;
    let age = async || {
        let body = search(&h, &admin, RESIDENTS, json!({"filter": {}})).await;
        body["residents"][0]["age"].clone()
    };
    let adults = json!({"age_from": 18});
    let minors = json!({"age_to": 17});

    assert_eq!(age().await, 17);
    assert_eq!(people(&h, &admin, adults.clone()).await, NOBODY);
    assert_eq!(people(&h, &admin, minors.clone()).await, ["Joko"]);

    // 25 November 2026, 17.30 in UTC, and half past midnight in the Village.
    h.clock.advance(Duration::minutes(9 * 60 + 30));
    assert_eq!(age().await, 18);
    assert_eq!(people(&h, &admin, adults).await, ["Joko"]);
    assert_eq!(people(&h, &admin, minors).await, NOBODY);
}

#[sqlx::test]
async fn a_row_names_the_family_and_hides_the_number(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, _) = village(&h, &admin).await;
    let reader = h.session(&[Permission::ResidentRead]).await;

    let filter = json!({"filter": {"text": WAGIYEM}});
    let body = search(&h, &reader, RESIDENTS, filter.clone()).await;
    assert_eq!(
        body,
        json!({"total": 1, "residents": [{
            "id": example["members"][1]["id"],
            "name": "Wagiyem", "sex": "female", "birth_date": "1983-07-15", "age": 43,
            "relationship": "wife", "nik_masked": "999999••••••••••", "nik_mismatch": false,
            "state": "active",
            "family": {
                "id": example["id"], "head_name": "Sutrisno", "place": example["place"],
            },
        }]})
    );
    let body = search(&h, &reader, FAMILIES, filter).await;
    assert_eq!(
        body,
        json!({"total": 1, "families": [{
            "id": example["id"], "head_name": "Sutrisno", "place": example["place"],
            "address": "Jl. Melati 7", "card_number_masked": "999999••••••••••",
            "members": 3, "changed_since_check": false, "matched_member": null,
        }]})
    );
}

#[sqlx::test]
async fn families_are_found_by_any_member_and_by_what_is_missing(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, other) = village(&h, &admin).await;
    let place = &example["place"];

    let rt = place["rt_id"].as_str().unwrap();
    let check = format!("/api/admin/population/rts/{rt}/check");
    let ticked = h.put(&check, &admin, json!({"checked": true})).await;
    assert_eq!(ticked.status, StatusCode::NO_CONTENT, "{}", ticked.body);
    single(&h, &admin, (1, 3), "Harto", json!({})).await;

    let cases: Vec<(Value, &[&str])> = vec![
        (json!({"text": "budi utoma"}), &["Sutrisno"]),
        (
            json!({"hamlet_id": other["place"]["hamlet_id"]}),
            &["Kartini"],
        ),
        (json!({"rw_id": place["rw_id"]}), &["Sutrisno", "Harto"]),
        (json!({"rt_id": rt}), &["Sutrisno", "Harto"]),
        (json!({"card_number_missing": true}), &["Harto", "Kartini"]),
        (json!({"changed_since_check": true}), &["Harto"]),
        (
            json!({"card_number_missing": true, "changed_since_check": true, "text": "kartini"}),
            &[],
        ),
    ];
    for (filter, expected) in cases {
        assert_eq!(
            heads(&h, &admin, filter.clone()).await,
            expected,
            "{filter}"
        );
    }
}

/// By Hamlet, RW and RT, and within an RT as its own list has them.
#[sqlx::test]
async fn families_come_as_one_walks_through_the_village(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for (place, address, name) in [
        ((2, 1), "Jl. Anggrek 1", "Adi"),
        ((1, 2), "Jl. Melati 10", "Budi"),
        ((1, 2), "Jl. Melati 7", "Candra"),
        ((1, 1), "Jl. Teratai 1", "Dewi"),
    ] {
        let mut input = family(&h).await;
        input["rt_id"] = json!(h.rt(place.0, place.1).await);
        input["card_number"] = Value::Null;
        input["address"] = address.into();
        input["members"] = json!([{"name": name, "sex": "male", "relationship": "head"}]);
        h.save(&admin, &input).await;
    }
    assert_eq!(
        heads(&h, &admin, json!({})).await,
        ["Dewi", "Candra", "Budi", "Adi"]
    );
}

#[sqlx::test]
async fn a_long_list_comes_in_pages(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    many(&h, 60).await;
    for (path, list) in [(RESIDENTS, "residents"), (FAMILIES, "families")] {
        let mut seen = Vec::new();
        for (page, length) in [(1, 50), (2, 10), (3, 0)] {
            let body = search(&h, &admin, path, json!({"filter": {}, "page": page})).await;
            assert_eq!(body["total"], 60, "{path}");
            let rows = body[list].as_array().unwrap();
            assert_eq!(rows.len(), length, "{path} {page}");
            seen.extend(rows.iter().map(|row| row["id"].to_string()));
        }
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 60, "{path}");
    }
}

#[sqlx::test]
async fn a_search_that_makes_no_sense_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let fields = |reply: &Reply| {
        let errors = reply.body["errors"].as_array().unwrap();
        errors
            .iter()
            .map(|e| format!("{} {}", e["field"], e["code"]).replace('"', ""))
            .collect::<Vec<_>>()
    };
    let long = "a".repeat(101);
    for (path, body, expected) in [
        (RESIDENTS, json!({"filter": {}, "page": 0}), "page invalid"),
        (FAMILIES, json!({"filter": {}, "page": 0}), "page invalid"),
        (
            RESIDENTS,
            json!({"filter": {"text": long}}),
            "text text_too_long",
        ),
        (
            FAMILIES,
            json!({"filter": {"text": long}}),
            "text text_too_long",
        ),
        (
            RESIDENTS,
            json!({"filter": {"age_from": -1}}),
            "age_from invalid",
        ),
        (
            RESIDENTS,
            json!({"filter": {"age_from": 18, "age_to": 17}}),
            "age_to age_range",
        ),
    ] {
        let reply = h.post(path, &admin, body).await;
        assert_problem(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(fields(&reply), [expected]);
    }
    // A misspelt filter must not answer with everyone.
    for path in [RESIDENTS, FAMILIES] {
        let reply = h
            .post(path, &admin, json!({"filter": {"hamlet": "Mawar"}}))
            .await;
        assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");
    }
}

/// `count` Families of one person each, spread over the RTs.
async fn many(h: &Harness, count: i32) {
    sqlx::query(
        "WITH rts AS (SELECT array_agg(id) AS ids FROM region_units WHERE level = 'rt'),
              made AS (INSERT INTO families (id, rt_id)
                       SELECT uuidv7(), ids[1 + n % array_length(ids, 1)]
                       FROM rts, generate_series(1, $1) n RETURNING id)
         INSERT INTO residents (family_id, position, name, sex, relationship)
         SELECT id, 1, translate(left(md5(id::text), 12), '0123456789', 'ghijklmnop'),
                'male', 'head'
         FROM made",
    )
    .bind(count)
    .execute(&h.pool)
    .await
    .unwrap();
}

/// Asks how PostgreSQL runs the very search of the API, without which every
/// name of the Village would be compared one by one. The settings are the
/// search's own: a transaction that began with a plan made for any filter
/// has to end up with one for this filter.
#[sqlx::test]
async fn a_name_search_uses_its_index(pool: PgPool) {
    let h = Harness::new(pool).await;
    many(&h, 6000).await;
    sqlx::query("ANALYZE residents, families")
        .execute(&h.pool)
        .await
        .unwrap();
    for (search, parameters) in [
        (
            include_str!("../src/population/search_residents.sql"),
            "'active', 'sutrsno', NULL, NULL, NULL, NULL, NULL, NULL, NULL, '2026-11-25', NULL,
             NULL, NULL, NULL, NULL, NULL, false, false",
        ),
        (
            include_str!("../src/population/search_families.sql"),
            "'sutrsno', NULL, NULL, NULL, NULL, false, false",
        ),
    ] {
        let mut tx = h.pool.begin().await.unwrap();
        run(&mut tx, "SET LOCAL plan_cache_mode = force_generic_plan").await;
        if parameters.starts_with("'active'") {
            let today = h.clock.now_for_test().date();
            matching(&mut tx, &ResidentFilter::default(), today)
                .await
                .unwrap();
        } else {
            matching_families(&mut tx, &FamilyFilter::default())
                .await
                .unwrap();
        }
        // `auto` would plan the first few searches of a connection like this
        // too, and then go over to one plan for any filter.
        let mode: String = sqlx::query_scalar("SHOW plan_cache_mode")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        assert_eq!(mode, "force_custom_plan");
        // Prepared, as the API sends it.
        run(&mut tx, &format!("PREPARE search AS {search}")).await;
        let plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "EXPLAIN (FORMAT JSON) EXECUTE search ({parameters})"
        )))
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        let plan = plan.to_string();
        assert!(plan.contains("residents_name_trgm"), "{plan}");
        // A plan for any filter keeps the parameters open.
        assert!(!plan.contains("$1"), "{plan}");
        run(&mut tx, "DEALLOCATE search").await;
    }
}

async fn run(conn: &mut PgConnection, statement: &str) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(statement.to_owned()))
        .execute(conn)
        .await
        .unwrap();
}

/// Everything else about them is the same, so only their ids tell where one
/// page ends and the next begins.
#[sqlx::test]
async fn namesakes_keep_their_order_from_page_to_page(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    // Ids in another order than the rows were written.
    sqlx::query(
        "WITH made AS (INSERT INTO families (id, rt_id)
                       SELECT gen_random_uuid(), $1 FROM generate_series(1, 60) RETURNING id)
         INSERT INTO residents (id, family_id, position, name, sex, relationship)
         SELECT gen_random_uuid(), id, 1, 'Sutrisno', 'male', 'head' FROM made",
    )
    .bind(h.rt(1, 1).await)
    .execute(&h.pool)
    .await
    .unwrap();
    for (path, list) in [(RESIDENTS, "residents"), (FAMILIES, "families")] {
        for text in [Value::Null, "sutrisno".into()] {
            let mut ids = Vec::new();
            for page in [1, 2] {
                let body = json!({"filter": {"text": text}, "page": page});
                let body = search(&h, &admin, path, body).await;
                let rows = body[list].as_array().unwrap();
                ids.extend(rows.iter().map(|row| row["id"].to_string()));
            }
            assert_eq!(ids.len(), 60, "{path} {text}");
            assert!(ids.is_sorted(), "{path} {text}");
        }
    }
}

#[sqlx::test]
async fn a_nul_in_the_text_is_a_space(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    village(&h, &admin).await;
    let filter = json!({"text": "Budi\u{0}Utomo\u{0}"});
    assert_eq!(people(&h, &admin, filter.clone()).await, ["Budi Utomo"]);
    assert_eq!(heads(&h, &admin, filter).await, ["Sutrisno"]);
}

#[sqlx::test]
async fn a_family_says_which_member_matched(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    village(&h, &admin).await;
    for (text, member) in [
        (json!("budi"), json!("Budi Utomo")),
        // The better match of the two.
        (json!("wagiyam"), json!("Wagiyem")),
        // The head, a number, nothing.
        (json!("sutrisno"), Value::Null),
        (json!(WAGIYEM), Value::Null),
        (Value::Null, Value::Null),
    ] {
        let body = json!({"filter": {"text": text, "rt_id": h.rt(1, 3).await}});
        let found = search(&h, &admin, FAMILIES, body).await;
        assert_eq!(found["families"][0]["matched_member"], member, "{text}");
        assert_eq!(found["total"], 1, "{text}");
    }

    // The head has the family name too, and yet it is Tigor who was looked for.
    let mut input = family(&h).await;
    input["card_number"] = Value::Null;
    input["members"] =
        json!([{"name": "Maruli Simanjuntak", "sex": "male", "relationship": "head"}]);
    add(&mut input, child("Tigor Simanjuntak"));
    h.save(&admin, &input).await;
    for (text, member) in [
        ("tigor simanjuntak", json!("Tigor Simanjuntak")),
        ("simanjuntak", Value::Null),
    ] {
        let found = search(&h, &admin, FAMILIES, json!({"filter": {"text": text}})).await;
        assert_eq!(found["families"][0]["matched_member"], member, "{text}");
    }
}

/// What the log holds of numbers that a search confirmed: the object's type
/// and id, the summary, and whom it concerns.
async fn confirmed(h: &Harness) -> Vec<(String, String, String, Vec<Uuid>)> {
    let found: Vec<(String, String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT object_type, object_id, summary, changes, resident_ids FROM audit_entries
         WHERE action = 'reveal' ORDER BY id",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap();
    found
        .into_iter()
        .map(|(kind, id, summary, changes, residents)| {
            assert_eq!(changes, json!([]));
            (kind, id, summary, residents)
        })
        .collect()
}

/// Six digits, the birth date and the sex leave few numbers to try, and one
/// that is found is known (D-68).
#[sqlx::test]
async fn a_number_confirmed_by_a_search_leaves_a_trace(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, _) = village(&h, &admin).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let id = |value: &Value| value.as_str().unwrap().to_owned();
    let member = |at: usize| Uuid::parse_str(&id(&example["members"][at]["id"])).unwrap();
    let ask = async |session: &Session, path: &str, text: &str| {
        let body = json!({"filter": {"text": text}});
        search(&h, session, path, body).await["total"].clone()
    };
    let of_resident = (
        "resident".to_owned(),
        member(0).to_string(),
        "Matched the number of a resident in a search".to_owned(),
        vec![member(0)],
    );
    let of_family = (
        "family".to_owned(),
        id(&example["id"]),
        "Matched the number of a family in a search".to_owned(),
        vec![member(0), member(1), member(2)],
    );

    // Who may see numbers leaves none, nor does a name or a wrong number.
    for path in [RESIDENTS, FAMILIES] {
        assert_ne!(ask(&admin, path, SUTRISNO).await, 0);
        assert_ne!(ask(&reader, path, "sutrisno").await, 0);
        assert_eq!(ask(&reader, path, "9999991203800002").await, 0);
        let body = json!({"filter": {"text": SUTRISNO, "rt_id": h.rt(1, 1).await}});
        assert_eq!(search(&h, &reader, path, body).await["total"], 0);
    }
    assert_eq!(confirmed(&h).await, []);

    // The answer stays, and the same search again soon after adds nothing.
    for path in [RESIDENTS, FAMILIES] {
        assert_eq!(ask(&reader, path, SUTRISNO).await, 1);
    }
    assert_eq!(confirmed(&h).await, std::slice::from_ref(&of_resident));
    for (path, count) in [(FAMILIES, 1), (RESIDENTS, 3)] {
        assert_eq!(ask(&reader, path, CARD).await, count);
    }
    assert_eq!(
        confirmed(&h).await,
        [of_resident.clone(), of_family.clone()]
    );

    // Another User's search is another trace, and so is one an hour later.
    let other = h.session(&[Permission::ResidentRead]).await;
    ask(&other, RESIDENTS, SUTRISNO).await;
    sqlx::query("UPDATE audit_entries SET at = at - interval '1 hour'")
        .execute(&h.pool)
        .await
        .unwrap();
    // It works on a locked Baseline.
    h.lock_baseline().await;
    ask(&reader, RESIDENTS, SUTRISNO).await;
    assert_eq!(
        confirmed(&h).await,
        [
            of_resident.clone(),
            of_family,
            of_resident.clone(),
            of_resident
        ]
    );
}

/// Whatever the filter leaves out, the number is the Family's: the same search
/// without the filter leaves no second entry, so the first names everyone.
#[sqlx::test]
async fn a_filtered_search_for_a_card_number_concerns_the_whole_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, _) = village(&h, &admin).await;
    let reader = h.session(&[Permission::ResidentRead]).await;
    let body = json!({"filter": {"text": CARD, "sex": "female"}});
    assert_eq!(search(&h, &reader, RESIDENTS, body).await["total"], 1);
    search(&h, &reader, RESIDENTS, json!({"filter": {"text": CARD}})).await;
    let everyone: Vec<Uuid> = example["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|member| Uuid::parse_str(member["id"].as_str().unwrap()).unwrap())
        .collect();
    let entries = confirmed(&h).await;
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].3, everyone);
}
