mod common;
mod population_harness;

use std::collections::BTreeSet;

use axum::http::{Method, StatusCode};
use population_harness::{
    CARD, FAMILIES, Harness, Reply, SUTRISNO, Session, WAGIYEM, add, assert_problem, child, family,
    locked::{self, Village, header, row},
};
use pranata::config::ResidentData;
use serde_json::{Value, json};
use sqlx::{PgPool, Postgres, Transaction};
use time::macros::datetime;
use uuid::Uuid;

const RESIDENTS: &str = "/api/admin/population/residents";

/// Every field error as `(field, code)`, in the order of the answer.
fn errors(reply: &Reply) -> Vec<(String, String)> {
    assert_problem(reply, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    reply.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|error| (text(&error["field"]), text(&error["code"])))
        .collect()
}

#[track_caller]
fn assert_error(reply: &Reply, field: &str, code: &str) {
    assert_eq!(errors(reply), [(field.to_owned(), code.to_owned())]);
    let answer = reply.body.to_string();
    for number in [CARD, SUTRISNO, WAGIYEM] {
        assert!(!answer.contains(number), "{answer}");
    }
}

fn path(family: &Value) -> String {
    format!("{FAMILIES}/{}", family["id"].as_str().unwrap())
}

fn resident_path(member: &Value) -> String {
    format!("{RESIDENTS}/{}", member["id"].as_str().unwrap())
}

fn uuid(value: &Value) -> Uuid {
    value["id"].as_str().unwrap().parse().unwrap()
}

/// A second Family without any number, at RT 1 of RW 2.
async fn neighbours(h: &Harness) -> Value {
    json!({
        "id": Uuid::new_v4(),
        "rt_id": h.rt(2, 1).await,
        "members": [{"name": "Kartini", "sex": "female", "relationship": "head"}],
    })
}

/// How many rows a query finds.
async fn count(pool: &PgPool, query: &'static str) -> i64 {
    sqlx::query_scalar(query).fetch_one(pool).await.unwrap()
}

/// An Audit Entry about population data, with the ids it carries.
#[derive(Debug)]
struct Entry {
    action: String,
    object: String,
    object_id: String,
    summary: String,
    changes: Value,
    residents: Vec<Uuid>,
}

async fn entries(pool: &PgPool) -> Vec<Entry> {
    let rows: Vec<(String, String, String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT action, object_type, object_id, summary, changes, resident_ids
         FROM audit_entries WHERE object_type IN ('family', 'resident') ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(
            |(action, object, object_id, summary, changes, residents)| Entry {
                action,
                object,
                object_id,
                summary,
                changes,
                residents,
            },
        )
        .collect()
}

/// The entries after the first `skip`, as `(action, object, changed fields,
/// residents)`.
async fn trail(pool: &PgPool, skip: usize) -> Vec<(String, String, Vec<String>, BTreeSet<Uuid>)> {
    entries(pool)
        .await
        .into_iter()
        .skip(skip)
        .map(|entry| {
            let fields = entry.changes.as_array().unwrap().iter();
            (
                entry.action,
                entry.object,
                fields
                    .map(|change| change["field"].as_str().unwrap().to_owned())
                    .collect(),
                entry.residents.into_iter().collect(),
            )
        })
        .collect()
}

fn line(
    action: &str,
    object: &str,
    fields: &[&str],
    residents: &[Uuid],
) -> (String, String, Vec<String>, BTreeSet<Uuid>) {
    (
        action.to_owned(),
        object.to_owned(),
        fields.iter().map(|&field| field.to_owned()).collect(),
        residents.iter().copied().collect(),
    )
}

#[sqlx::test]
async fn a_family_is_saved_with_only_what_must_be_known(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let input = neighbours(&h).await;
    let saved = h.save(&admin, &input).await;

    let reply = h.get(&path(&input), &admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body, saved);
    let hamlet: Uuid = sqlx::query_scalar("SELECT id FROM region_units WHERE name = 'Melati'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let rw: Uuid = sqlx::query_scalar("SELECT id FROM region_units WHERE parent_id = $1")
        .bind(hamlet)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(
        reply.body,
        json!({
            "id": input["id"],
            "updated_at": saved["updated_at"],
            "place": {
                "rt_id": input["rt_id"], "rt": 1, "rw_id": rw, "rw": 2,
                "hamlet_id": hamlet, "hamlet": "Melati",
            },
            "address": null,
            "card_number_masked": null,
            "members": [{
                "id": saved["members"][0]["id"],
                "name": "Kartini", "sex": "female", "relationship": "head", "state": "active",
                "nik_masked": null, "nik_mismatch": false, "birth_date": null,
                "birth_place": null, "citizenship": null, "religion": null, "education": null,
                "occupation": null, "marital_status": null, "reads": null, "father_name": null,
                "mother_name": null, "notes": null, "unknown_fields": [],
            }],
        })
    );
}

/// D-63 names every field Pranata keeps about people. A new one needs a new
/// decision, not only a new line here.
#[test]
fn the_fields_are_pinned() {
    let document = serde_json::to_value(pranata::openapi::document()).unwrap();
    let keys = |schema: &str| -> BTreeSet<String> {
        document["components"]["schemas"][schema]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    let expected = |fields: &[&str]| -> BTreeSet<String> {
        fields.iter().map(|&field| field.to_owned()).collect()
    };
    assert_eq!(
        keys("FamilyInput"),
        expected(&[
            "id",
            "updated_at",
            "rt_id",
            "card_number",
            "address",
            "members"
        ])
    );
    let person = [
        "name",
        "sex",
        "relationship",
        "birth_date",
        "citizenship",
        "birth_place",
        "religion",
        "education",
        "occupation",
        "marital_status",
        "reads",
        "father_name",
        "mother_name",
        "notes",
    ];
    assert_eq!(
        keys("MemberInput"),
        expected(&[&person[..], &["id", "nik"]].concat())
    );
    assert_eq!(
        keys("MemberDetail"),
        expected(
            &[
                &person[..],
                &[
                    "id",
                    "nik_masked",
                    "nik_mismatch",
                    "state",
                    "unknown_fields"
                ]
            ]
            .concat()
        )
    );
}

/// Every field goes in and comes out, trimmed.
#[sqlx::test]
async fn a_family_is_kept_as_typed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    input["address"] = "  Jl. Melati 7 ".into();
    let head = json!({
        "id": null, "nik": SUTRISNO, "name": "  Sutrisno ", "sex": "male",
        "relationship": "head", "birth_date": "1980-03-12", "birth_place": "Pekanbaru",
        "citizenship": "wni", "religion": "islam", "education": "senior", "occupation": 9,
        "marital_status": "married", "reads": "al", "father_name": "Paijo",
        "mother_name": "Tukinem", "notes": "   ",
    });
    input["members"][0] = head.clone();
    let saved = h.save(&admin, &input).await;
    assert_eq!(saved["card_number_masked"], "999999••••••••••");
    assert_eq!(saved["members"][0]["nik_masked"], "999999••••••••••");

    let form = h.form(&admin, &input["id"]).await;
    let mut expected = head;
    expected["id"] = saved["members"][0]["id"].clone();
    expected["name"] = "Sutrisno".into();
    expected["notes"] = Value::Null;
    assert_eq!(form["members"][0], expected);
    assert_eq!(form["address"], "Jl. Melati 7");
    assert_eq!(form["card_number"], CARD);
    assert_eq!(form["updated_at"], saved["updated_at"]);

    // The form sent back unchanged changes nothing and leaves no trace.
    let before = entries(&h.pool).await.len();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body, saved);
    assert_eq!(entries(&h.pool).await.len(), before);
}

#[sqlx::test]
async fn a_repeated_save_makes_one_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    let saved = h.save(&admin, &input).await;

    let again = h.post(FAMILIES, &admin, input.clone()).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body, saved);

    input["members"][1]["name"] = "Wagiyah".into();
    let other = h.post(FAMILIES, &admin, input).await;
    assert_problem(&other, StatusCode::CONFLICT, "stale_write");

    assert_eq!(count(&h.pool, "SELECT count(*) FROM families").await, 1);
    assert_eq!(count(&h.pool, "SELECT count(*) FROM residents").await, 2);
    assert_eq!(entries(&h.pool).await.len(), 1);
    let now = h.get(&path(&saved), &admin).await;
    assert_eq!(now.body, saved);
}

/// The second press of "Simpan" may arrive while the first is still running.
#[sqlx::test]
async fn the_same_save_twice_at_once_makes_one_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let input = family(&h).await;
    let (a, b, c) = tokio::join!(
        h.post(FAMILIES, &admin, input.clone()),
        h.post(FAMILIES, &admin, input.clone()),
        h.post(FAMILIES, &admin, input.clone()),
    );
    let mut statuses = [a.status, b.status, c.status];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::OK, StatusCode::CREATED],
        "{} {} {}",
        a.body,
        b.body,
        c.body
    );
    assert_eq!(a.body, b.body);
    assert_eq!(entries(&h.pool).await.len(), 1);
}

#[sqlx::test]
async fn numbers_are_unique_over_everyone(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let first = h.save(&admin, &family(&h).await).await;

    let mut other = neighbours(&h).await;
    other["card_number"] = CARD.into();
    let reply = h.post(FAMILIES, &admin, other.clone()).await;
    assert_error(&reply, "card_number", "card_number_taken");

    other["card_number"] = Value::Null;
    other["members"][0]["nik"] = SUTRISNO.into();
    let reply = h.post(FAMILIES, &admin, other.clone()).await;
    assert_error(&reply, "members.0.nik", "nik_taken");

    sqlx::query("UPDATE residents SET state = 'died' WHERE id = $1")
        .bind(uuid(&first["members"][0]))
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = h.post(FAMILIES, &admin, other.clone()).await;
    assert_error(&reply, "members.0.nik", "nik_taken");

    // The same holds when a Family is changed.
    other["members"][0]["nik"] = Value::Null;
    let saved = h.save(&admin, &other).await;
    let mut form = h.form(&admin, &saved["id"]).await;
    form["card_number"] = CARD.into();
    form["members"][0]["nik"] = WAGIYEM.into();
    let reply = h.put(&path(&saved), &admin, form).await;
    assert_eq!(
        errors(&reply),
        [
            ("card_number".to_owned(), "card_number_taken".to_owned()),
            ("members.0.nik".to_owned(), "nik_taken".to_owned()),
        ]
    );
}

#[sqlx::test]
async fn a_family_has_one_head(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;

    input["members"][0]["relationship"] = "husband".into();
    let reply = h.post(FAMILIES, &admin, input.clone()).await;
    assert_error(&reply, "members", "head_missing");

    input["members"][0]["relationship"] = "head".into();
    input["members"][1]["relationship"] = "head".into();
    let reply = h.post(FAMILIES, &admin, input.clone()).await;
    assert_error(&reply, "members", "head_twice");

    let mut nobody = input.clone();
    nobody["members"] = json!([]);
    let reply = h.post(FAMILIES, &admin, nobody).await;
    assert_error(&reply, "members", "head_missing");

    input["members"][1]["relationship"] = "wife".into();
    h.save(&admin, &input).await;
    // Both ways round, because the index on the head is checked row by row.
    for (first, second) in [("husband", "head"), ("head", "wife")] {
        let mut form = h.form(&admin, &input["id"]).await;
        form["members"][0]["relationship"] = first.into();
        form["members"][1]["relationship"] = second.into();
        let reply = h.put(&path(&input), &admin, form).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body["members"][0]["relationship"], first);
        assert_eq!(reply.body["members"][1]["relationship"], second);
    }
}

/// Someone who died or left keeps their record and their old place; the head
/// is chosen among the others.
#[sqlx::test]
async fn only_active_members_count_for_the_head(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    sqlx::query("UPDATE residents SET state = 'died' WHERE id = $1")
        .bind(uuid(&saved["members"][0]))
        .execute(&h.pool)
        .await
        .unwrap();
    let mut form = h.form(&admin, &saved["id"]).await;
    form["address"] = "Jl. Melati 9".into();
    let reply = h.put(&path(&saved), &admin, form.clone()).await;
    assert_error(&reply, "members", "head_missing");

    form["members"][1]["relationship"] = "head".into();
    let reply = h.put(&path(&saved), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["members"][0]["state"], "died");
    assert_eq!(reply.body["members"][0]["relationship"], "head");
}

/// Two NIKs typed in each other's row are put right in one save.
#[sqlx::test]
async fn two_members_trade_their_niks(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    input["members"][0]["nik"] = WAGIYEM.into();
    input["members"][1]["nik"] = SUTRISNO.into();
    h.save(&admin, &input).await;
    let mut form = h.form(&admin, &input["id"]).await;
    form["members"][0]["nik"] = SUTRISNO.into();
    form["members"][1]["nik"] = WAGIYEM.into();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["members"][0]["nik_mismatch"], false);
    let form = h.form(&admin, &input["id"]).await;
    assert_eq!(form["members"][0]["nik"], SUTRISNO);
    assert_eq!(form["members"][1]["nik"], WAGIYEM);
}

#[sqlx::test]
async fn each_wrong_field_is_named(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let base = family(&h).await;
    let hamlet: Uuid = sqlx::query_scalar("SELECT id FROM region_units WHERE name = 'Mawar'")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE region_units SET is_active = false WHERE id = $1")
        .bind(h.rt(1, 1).await)
        .execute(&h.pool)
        .await
        .unwrap();
    let cases = [
        ("/members/1/nik", json!("999999550783000"), "nik_format"),
        ("/members/1/nik", json!(SUTRISNO), "nik_twice"),
        ("/members/1/nik", json!(CARD), "nik_is_card_number"),
        (
            "/card_number",
            json!("99999901012000011"),
            "card_number_format",
        ),
        ("/members/0/name", json!("  "), "required"),
        ("/members/0/name", json!("a".repeat(101)), "text_too_long"),
        // The day after the harness's today.
        (
            "/members/0/birth_date",
            json!("2026-11-26"),
            "birth_date_future",
        ),
        // Impossible days, and a year with a digit missing.
        ("/members/0/birth_date", json!("1980-02-31"), "invalid"),
        ("/members/0/birth_date", json!("1981-02-29"), "invalid"),
        ("/members/0/birth_date", json!("0198-03-12"), "invalid"),
        ("/members/0/occupation", json!(100), "invalid"),
        ("/rt_id", json!(Uuid::new_v4()), "rt_unknown"),
        ("/rt_id", json!(hamlet), "rt_unknown"),
        ("/rt_id", json!(h.rt(1, 1).await), "rt_inactive"),
        ("/address", json!("a".repeat(201)), "text_too_long"),
    ];
    for (pointer, value, code) in cases {
        let mut input = base.clone();
        // A key the example leaves out is added.
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        input
            .pointer_mut(parent)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .insert(key.to_owned(), value);
        let reply = h.post(FAMILIES, &admin, input).await;
        let field = pointer[1..].replace('/', ".");
        assert_error(&reply, &field, code);
    }

    let mut many = base.clone();
    for _ in 0..39 {
        add(&mut many, child("Budi"));
    }
    let reply = h.post(FAMILIES, &admin, many.clone()).await;
    assert_error(&reply, "members", "too_many_items");

    // Every mistake is named at once.
    let mut wrong = base.clone();
    wrong["rt_id"] = json!(Uuid::new_v4());
    wrong["members"][0]["name"] = "".into();
    wrong["members"][0]["relationship"] = "husband".into();
    let reply = h.post(FAMILIES, &admin, wrong).await;
    let named: BTreeSet<String> = errors(&reply).into_iter().map(|(_, code)| code).collect();
    assert_eq!(
        named,
        ["head_missing", "required", "rt_unknown"]
            .map(str::to_owned)
            .into()
    );
    assert_eq!(count(&h.pool, "SELECT count(*) FROM families").await, 0);

    // Today is a birth date, and 40 members fit.
    many["members"].as_array_mut().unwrap().pop();
    many["members"][39]["birth_date"] = "2026-11-25".into();
    h.save(&admin, &many).await;
}

#[sqlx::test]
async fn a_nik_that_differs_is_saved_and_marked(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    input["members"][0]["sex"] = "female".into();
    let saved = h.save(&admin, &input).await;
    assert_eq!(saved["members"][0]["nik_mismatch"], true);
    assert_eq!(saved["members"][1]["nik_mismatch"], false);
    // Put right, the mark goes.
    let mut form = h.form(&admin, &input["id"]).await;
    form["members"][0]["sex"] = "male".into();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.body["members"][0]["nik_mismatch"], false);
}

#[sqlx::test]
async fn an_older_copy_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let input = family(&h).await;
    h.save(&admin, &input).await;
    let old = h.form(&admin, &input["id"]).await;
    let mut form = old.clone();
    // A change of a member alone moves the Family's token.
    form["members"][1]["name"] = "Wagiyah".into();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_ne!(reply.body["updated_at"], old["updated_at"]);

    let reply = h.put(&path(&input), &admin, old.clone()).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");

    let mut without = old.clone();
    without["updated_at"] = Value::Null;
    let reply = h.put(&path(&input), &admin, without).await;
    assert_error(&reply, "updated_at", "required");
    let mut elsewhere = h.form(&admin, &input["id"]).await;
    elsewhere["id"] = json!(Uuid::new_v4());
    let reply = h.put(&path(&input), &admin, elsewhere).await;
    assert_error(&reply, "id", "invalid");
}

/// A member left out is deleted, a new one is added, and the order of the
/// form is the order of the card.
#[sqlx::test]
async fn a_save_replaces_the_members(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    add(&mut input, child("Budi"));
    let saved = h.save(&admin, &input).await;
    let ids: Vec<Uuid> = (0..3).map(|n| uuid(&saved["members"][n])).collect();
    let mut form = h.form(&admin, &input["id"]).await;
    let members = form["members"].as_array_mut().unwrap();
    // Wagiyem goes, and her NIK passes to someone new.
    members.remove(1);
    members.insert(
        1,
        json!({
            "nik": WAGIYEM, "name": "Sulastri", "sex": "female", "relationship": "wife",
        }),
    );
    let seen = entries(&h.pool).await.len();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let names: Vec<&str> = (0..3)
        .map(|n| reply.body["members"][n]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Sutrisno", "Sulastri", "Budi"]);
    let new = uuid(&reply.body["members"][1]);
    assert_eq!(uuid(&reply.body["members"][2]), ids[2]);
    assert_eq!(
        trail(&h.pool, seen).await,
        [
            line("delete", "resident", &[], &[ids[1]]),
            line("create", "resident", &[], &[new]),
        ]
    );

    // Another order alone is a change of the Family, not of a person.
    let mut form = h.form(&admin, &input["id"]).await;
    form["members"].as_array_mut().unwrap().swap(1, 2);
    let seen = entries(&h.pool).await.len();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.body["members"][1]["name"], "Budi");
    assert_eq!(
        trail(&h.pool, seen).await,
        [line("update", "family", &[], &[ids[0], ids[2], new])]
    );
}

async fn transfer(
    h: &Harness,
    session: &Session,
    member: &Value,
    from: &Value,
    to: &Value,
    relationship: &str,
) -> Reply {
    h.post(
        &format!("{}/transfer", resident_path(member)),
        session,
        json!({
            "family_id": to["id"], "relationship": relationship,
            "updated_at": from["updated_at"],
        }),
    )
    .await
}

#[sqlx::test]
async fn a_member_moves_to_another_family(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let from = h.save(&admin, &family(&h).await).await;
    let to = h.save(&admin, &neighbours(&h).await).await;
    let (sutrisno, wagiyem) = (&from["members"][0], &from["members"][1]);
    let seen = entries(&h.pool).await.len();

    let reply = transfer(&h, &admin, sutrisno, &from, &to, "relative").await;
    assert_problem(&reply, StatusCode::CONFLICT, "head_must_stay");
    let reply = transfer(&h, &admin, wagiyem, &from, &to, "head").await;
    assert_error(&reply, "relationship", "head_twice");
    let nowhere = json!({"id": Uuid::new_v4()});
    let reply = transfer(&h, &admin, wagiyem, &from, &nowhere, "relative").await;
    assert_error(&reply, "family_id", "family_not_found");
    let reply = transfer(&h, &admin, wagiyem, &from, &from, "relative").await;
    assert_error(&reply, "family_id", "invalid");
    let stale = json!({"updated_at": to["updated_at"]});
    let reply = transfer(&h, &admin, wagiyem, &stale, &to, "relative").await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    assert_eq!(entries(&h.pool).await.len(), seen);

    let reply = transfer(&h, &admin, wagiyem, &from, &to, "relative").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["resident"]["id"], wagiyem["id"]);
    assert_eq!(reply.body["resident"]["relationship"], "relative");
    let left = h.get(&path(&from), &admin).await.body;
    let joined = h.get(&path(&to), &admin).await.body;
    assert_eq!(reply.body["family"], joined);
    assert_eq!(left["members"].as_array().unwrap().len(), 1);
    assert_eq!(joined["members"][1]["name"], "Wagiyem");
    assert_ne!(left["updated_at"], from["updated_at"]);
    assert_ne!(joined["updated_at"], to["updated_at"]);
    assert_eq!(
        trail(&h.pool, seen).await,
        [line(
            "update",
            "resident",
            &["family_id", "relationship"],
            &[uuid(wagiyem)]
        )]
    );

    // The last one takes the Family along.
    let reply = transfer(&h, &admin, sutrisno, &left, &joined, "relative").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let gone = h.get(&path(&from), &admin).await;
    assert_problem(&gone, StatusCode::NOT_FOUND, "family_not_found");
    let names: Vec<&str> = (0..3)
        .map(|n| reply.body["family"]["members"][n]["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Kartini", "Wagiyem", "Sutrisno"]);
}

/// A transfer leaves a gap in the order, which is no change of its own.
#[sqlx::test]
async fn an_unchanged_form_after_a_transfer_leaves_no_trace(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    add(&mut input, child("Budi"));
    let from = h.save(&admin, &input).await;
    let to = h.save(&admin, &neighbours(&h).await).await;
    let reply = transfer(&h, &admin, &from["members"][1], &from, &to, "relative").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let form = h.form(&admin, &from["id"]).await;
    let seen = entries(&h.pool).await.len();
    let reply = h.put(&path(&from), &admin, form.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["updated_at"], form["updated_at"]);
    assert_eq!(entries(&h.pool).await.len(), seen);
}

/// Two transfers that cross, beside a writer that locks by id like them: it
/// holds the first Family and takes the second while both transfers wait. One
/// that locked in another order would hold the second already.
#[sqlx::test]
async fn two_transfers_that_cross_do_not_deadlock(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (low, high) = (Uuid::from_u128(1), Uuid::from_u128(2));
    // The higher id is stored first, so the order of the table is not that of
    // the ids.
    let mut input = family(&h).await;
    input["id"] = json!(high);
    let a = h.save(&admin, &input).await;
    let mut input = neighbours(&h).await;
    input["id"] = json!(low);
    add(&mut input, child("Budi"));
    let b = h.save(&admin, &input).await;

    let mut writer = h.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM families WHERE id = $1 FOR UPDATE")
        .bind(low)
        .execute(&mut *writer)
        .await
        .unwrap();
    let (one, two, ()) = tokio::join!(
        transfer(&h, &admin, &a["members"][1], &a, &b, "relative"),
        transfer(&h, &admin, &b["members"][1], &b, &a, "relative"),
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            sqlx::query("SELECT id FROM families WHERE id = $1 FOR UPDATE NOWAIT")
                .bind(high)
                .execute(&mut *writer)
                .await
                .expect("a transfer holds the second Family while it waits for the first");
            writer.commit().await.unwrap();
        },
    );
    // The second sees that its Family changed.
    let mut statuses = [one.status, two.status];
    statuses.sort();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CONFLICT],
        "{} {}",
        one.body,
        two.body
    );
}

/// Every save stops before its second member until the answer is committed, so
/// that two have both written their first if nothing holds one of them back.
async fn stop_before_the_second(h: &Harness) -> Transaction<'static, Postgres> {
    for statement in [
        "CREATE FUNCTION stop_before_the_second() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN PERFORM pg_advisory_xact_lock_shared(1); RETURN NEW; END $$",
        "CREATE TRIGGER stop BEFORE INSERT ON residents FOR EACH ROW
         WHEN (NEW.position = 2) EXECUTE FUNCTION stop_before_the_second()",
    ] {
        sqlx::query(statement).execute(&h.pool).await.unwrap();
    }
    let mut gate = h.pool.begin().await.unwrap();
    sqlx::query("SELECT pg_advisory_xact_lock(1)")
        .execute(&mut *gate)
        .await
        .unwrap();
    gate
}

/// Two Users type the same two people, whose NIKs nobody has yet, in opposite
/// order. Each would hold the NIK the other asks for next.
#[sqlx::test]
async fn the_same_people_in_another_order_do_not_deadlock(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    // The very first write holds back every other one by itself.
    h.save(&admin, &neighbours(&h).await).await;
    let gate = stop_before_the_second(&h).await;

    let mut one = family(&h).await;
    one["card_number"] = Value::Null;
    let mut two = one.clone();
    two["id"] = json!(Uuid::new_v4());
    two["members"].as_array_mut().unwrap().reverse();
    let (a, b, ()) = tokio::join!(
        h.post(FAMILIES, &admin, one),
        h.post(FAMILIES, &admin, two),
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            gate.commit().await.unwrap();
        },
    );
    let (saved, refused) = if a.status == StatusCode::CREATED {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.body);
    assert_eq!(
        errors(&refused),
        ["members.0.nik", "members.1.nik"].map(|field| (field.to_owned(), "nik_taken".to_owned()))
    );
    assert_eq!(count(&h.pool, "SELECT count(*) FROM families").await, 2);
}

/// D-69: what changed about a person is kept, for those who may see it.
#[sqlx::test]
async fn a_transfer_is_recorded_as_personal(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let from = h.save(&admin, &family(&h).await).await;
    let to = h.save(&admin, &neighbours(&h).await).await;
    let reply = transfer(&h, &admin, &from["members"][1], &from, &to, "relative").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let entry = entries(&h.pool).await.pop().unwrap();
    assert_eq!(
        entry.changes,
        json!([
            {
                "field": "family_id", "before": from["id"], "after": to["id"],
                "sensitive": true,
            },
            {
                "field": "relationship", "before": "wife", "after": "relative",
                "sensitive": true,
            },
        ])
    );
}

#[sqlx::test]
async fn a_transfer_needs_a_head_and_room(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let from = h.save(&admin, &family(&h).await).await;
    let wagiyem = &from["members"][1];

    let mut full = neighbours(&h).await;
    for _ in 0..39 {
        add(&mut full, child("Budi"));
    }
    let full = h.save(&admin, &full).await;
    let reply = transfer(&h, &admin, wagiyem, &from, &full, "relative").await;
    assert_error(&reply, "family_id", "too_many_items");

    // Its only member died, so whoever joins is the head.
    let empty = h.save(&admin, &neighbours(&h).await).await;
    sqlx::query("UPDATE residents SET state = 'died' WHERE id = $1")
        .bind(uuid(&empty["members"][0]))
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = transfer(&h, &admin, wagiyem, &from, &empty, "relative").await;
    assert_error(&reply, "relationship", "head_missing");
    let reply = transfer(&h, &admin, wagiyem, &from, &empty, "head").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

/// A reader that has begun shows the Family as it stood then, not half of a
/// change saved meanwhile.
#[sqlx::test]
async fn a_family_is_read_at_one_moment(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let wagiyem = &saved["members"][1];

    // Stops the reader between the Family and its members.
    let mut writer = h.pool.begin().await.unwrap();
    for statement in [
        "LOCK TABLE residents IN ACCESS EXCLUSIVE MODE",
        "UPDATE residents SET birth_place = 'Pekanbaru'",
        "UPDATE families SET updated_at = clock_timestamp()",
    ] {
        sqlx::query(statement).execute(&mut *writer).await.unwrap();
    }
    let family_path = path(&saved);
    let (reply, ()) = tokio::join!(h.get(&family_path, &admin), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        writer.commit().await.unwrap();
    });
    assert_eq!(reply.body, saved);

    // Stops the reader between finding the Resident's Family and reading it,
    // while the Resident goes to another.
    let saved = h.get(&family_path, &admin).await.body;
    let to = h.save(&admin, &neighbours(&h).await).await;
    let mut writer = h.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE families IN ACCESS EXCLUSIVE MODE")
        .execute(&mut *writer)
        .await
        .unwrap();
    sqlx::query("UPDATE residents SET family_id = $1, position = 2 WHERE id = $2")
        .bind(uuid(&to))
        .bind(uuid(wagiyem))
        .execute(&mut *writer)
        .await
        .unwrap();
    let resident_path = resident_path(wagiyem);
    let (reply, ()) = tokio::join!(h.get(&resident_path, &admin), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        writer.commit().await.unwrap();
    });
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["family"], saved);
}

#[sqlx::test]
async fn a_family_is_deleted_with_its_members(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let reply = h.remove(&admin, &saved).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(count(&h.pool, "SELECT count(*) FROM residents").await, 0);
    let ids: Vec<Uuid> = (0..2).map(|n| uuid(&saved["members"][n])).collect();
    assert_eq!(
        trail(&h.pool, 1).await,
        [line("delete", "family", &[], &ids)]
    );
    let again = h.remove(&admin, &saved).await;
    assert_problem(&again, StatusCode::NOT_FOUND, "family_not_found");
    let resident = h.get(&resident_path(&saved["members"][0]), &admin).await;
    assert_problem(&resident, StatusCode::NOT_FOUND, "resident_not_found");
    // Its numbers are free again.
    h.save(&admin, &family(&h).await).await;
}

/// Nobody deletes who they have not seen: a colleague may have added somebody.
#[sqlx::test]
async fn a_family_that_changed_since_it_was_read_is_not_deleted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let seen = h.save(&admin, &family(&h).await).await;
    let mut form = h.form(&admin, &seen["id"]).await;
    add(&mut form, child("Budi"));
    let now = h.put(&path(&seen), &admin, form).await.body;

    let reply = h.remove(&admin, &seen).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    assert_eq!(h.get(&path(&seen), &admin).await.body, now);
    let reply = h.delete(&path(&seen), &admin, json!({})).await;
    assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");

    let reply = h.remove(&admin, &now).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

#[sqlx::test]
async fn a_locked_baseline_adds_and_removes_nobody(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let mut other = neighbours(&h).await;
    let to = h.save(&admin, &other).await;
    h.lock_baseline().await;

    other["id"] = json!(Uuid::new_v4());
    let wagiyem = &saved["members"][1];
    for reply in [
        h.post(FAMILIES, &admin, other).await,
        h.remove(&admin, &saved).await,
        transfer(&h, &admin, wagiyem, &saved, &to, "relative").await,
    ] {
        assert_problem(&reply, StatusCode::CONFLICT, "population_locked");
    }

    let reply = h.get(&path(&saved), &admin).await;
    assert_eq!(reply.body, saved);
    for (method, path) in [
        (Method::GET, resident_path(wagiyem)),
        (Method::POST, format!("{}/reveal", resident_path(wagiyem))),
        (Method::POST, format!("{}/reveal", path(&saved))),
        (Method::POST, format!("{RESIDENTS}/lookup")),
    ] {
        let reply = h.send(method, &path, &admin).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
    }
}

#[sqlx::test]
async fn the_audit_log_names_nobody(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let input = family(&h).await;
    let saved = h.save(&admin, &input).await;
    let (sutrisno, wagiyem) = (uuid(&saved["members"][0]), uuid(&saved["members"][1]));
    let both = [sutrisno, wagiyem];

    let mut form = h.form(&admin, &input["id"]).await;
    form["members"][1]["name"] = "Wagiyah".into();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let mut form = h.form(&admin, &input["id"]).await;
    form["members"][0]["nik"] = "9999991203800009".into();
    form["card_number"] = "9999990101200009".into();
    form["address"] = "Jl. Melati 9".into();
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    let reveal = format!("{}/reveal", resident_path(&saved["members"][0]));
    let reply = h.post(&reveal, &admin, json!({})).await;
    assert_eq!(
        reply.body,
        json!({"nik": "9999991203800009", "card_number": "9999990101200009"})
    );
    let last = h.get(&path(&input), &admin).await.body;
    h.remove(&admin, &last).await;

    assert_eq!(
        trail(&h.pool, 0).await,
        [
            line("create", "family", &[], &both),
            line("reveal", "family", &[], &both),
            line("update", "resident", &["name"], &[wagiyem]),
            line("reveal", "family", &[], &both),
            line("update", "resident", &["nik"], &[sutrisno]),
            line("update", "family", &["card_number", "address"], &both),
            line("reveal", "resident", &[], &[sutrisno]),
            line("delete", "family", &[], &both),
        ]
    );
    let names = ["Sutrisno", "Wagiye", "Wagiya", "Melati"];
    for entry in entries(&h.pool).await {
        for text in [&entry.summary, &entry.object_id] {
            assert!(!names.iter().any(|name| text.contains(name)), "{entry:?}");
            assert!(!text.contains("999999"), "{entry:?}");
        }
        // No number at all, and names only where a reader without
        // `resident.read` does not see them.
        assert!(!entry.changes.to_string().contains("999999"), "{entry:?}");
        for change in entry.changes.as_array().unwrap() {
            assert_eq!(change["sensitive"], true, "{entry:?}");
        }
    }
}

#[sqlx::test]
async fn two_people_type_the_same_card_at_once(pool: PgPool) {
    let logs = common::capture_logs();
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let one = family(&h).await;
    // The same card, typed without the NIKs.
    let mut two = neighbours(&h).await;
    two["card_number"] = CARD.into();
    let (a, b) = tokio::join!(h.post(FAMILIES, &admin, one), h.post(FAMILIES, &admin, two),);
    let (saved, refused) = if a.status == StatusCode::CREATED {
        (a, b)
    } else {
        (b, a)
    };
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.body);
    assert_error(&refused, "card_number", "card_number_taken");
    assert_eq!(count(&h.pool, "SELECT count(*) FROM families").await, 1);

    let output = logs.text();
    for secret in [CARD, SUTRISNO, WAGIYEM, "Sutrisno", "Wagiyem", "Kartini"] {
        assert!(!output.contains(secret), "{secret} is in the log");
    }
}

/// The checks of a save cannot see one that has not ended yet; the database's
/// own refusal then names the same field.
#[sqlx::test]
async fn a_number_saved_meanwhile_is_named_at_its_field(pool: PgPool) {
    let logs = common::capture_logs();
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    for (card, nik, field, code) in [
        (Some(CARD), None, "card_number", "card_number_taken"),
        (None, Some(WAGIYEM), "members.1.nik", "nik_taken"),
    ] {
        sqlx::query("DELETE FROM residents")
            .execute(&h.pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM families")
            .execute(&h.pool)
            .await
            .unwrap();
        let mut running = h.pool.begin().await.unwrap();
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO families (id, rt_id, card_number) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(h.rt(1, 1).await)
            .bind(card)
            .execute(&mut *running)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO residents (family_id, position, nik, name, sex, relationship)
             VALUES ($1, 1, $2, $3, 'female', 'head')",
        )
        .bind(id)
        .bind(nik)
        .bind("Kartini")
        .execute(&mut *running)
        .await
        .unwrap();
        let input = family(&h).await;
        let (reply, ()) = tokio::join!(h.post(FAMILIES, &admin, input), async {
            common::wait_for_a_lock_wait(&h.pool).await;
            running.commit().await.unwrap();
        });
        assert_error(&reply, field, code);
        assert_eq!(count(&h.pool, "SELECT count(*) FROM families").await, 1);
    }
    let output = logs.text();
    assert!(!output.contains(WAGIYEM) && !output.contains(CARD));
}

#[sqlx::test]
async fn a_lookup_names_the_family_that_has_it(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let lookup = format!("{RESIDENTS}/lookup");
    let found = json!({"id": saved["id"], "head_name": "Sutrisno", "place": saved["place"]});
    let ask = async |body: Value| {
        let reply = h.post(&lookup, &admin, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body["matches"].clone()
    };
    let by = |kind: &str, resident: Value| json!([{"kind": kind, "family": found, "resident": resident}]);
    let wagiyem = json!({
        "id": saved["members"][1]["id"], "name": "Wagiyem", "state": "active",
    });

    assert_eq!(
        ask(json!({"card_number": CARD})).await,
        by("card_number", Value::Null)
    );
    assert_eq!(
        ask(json!({"nik": WAGIYEM})).await,
        by("nik", wagiyem.clone())
    );
    let name = json!({"name": " wagiyem ", "birth_date": "1983-07-15"});
    assert_eq!(ask(name).await, by("name_and_birth_date", wagiyem));
    let all = json!({
        "card_number": CARD, "nik": WAGIYEM, "name": "Wagiyem", "birth_date": "1983-07-15",
    });
    assert_eq!(ask(all.clone()).await.as_array().unwrap().len(), 3);

    let mut own = all;
    own["except_family"] = saved["id"].clone();
    for nothing in [
        own,
        json!({}),
        json!({"nik": &WAGIYEM[..15], "card_number": &CARD[..6]}),
        // A NIK is not a card number.
        json!({"card_number": WAGIYEM}),
        json!({"name": "Wagiyem"}),
        json!({"birth_date": "1983-07-15"}),
        json!({"name": "Wagiyem", "birth_date": "1983-07-16"}),
    ] {
        assert_eq!(ask(nothing.clone()).await, json!([]), "{nothing}");
    }
    let reply = h
        .post(&lookup, &admin, json!({"birth_date": "1983-02-31"}))
        .await;
    assert_error(&reply, "birth_date", "invalid");
}

/// After a rollback this release reads what a newer one wrote (D-50).
#[sqlx::test]
async fn a_word_of_a_newer_release_is_read(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    sqlx::query(
        "UPDATE residents SET religion = 'new', occupation = 120,
                relationship = CASE relationship WHEN 'wife' THEN 'new' ELSE relationship END",
    )
    .execute(&h.pool)
    .await
    .unwrap();
    let reply = h.get(&path(&saved), &admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["members"][1]["religion"], Value::Null);
    assert_eq!(reply.body["members"][1]["occupation"], Value::Null);
    assert_eq!(reply.body["members"][1]["relationship"], "other");
}

/// Whoever only changes place keeps such a word: this release read it as
/// something else and must not write that back.
#[sqlx::test]
async fn a_word_of_a_newer_release_survives_a_new_place(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    add(&mut input, child("Budi"));
    add(&mut input, child("Joko"));
    let saved = h.save(&admin, &input).await;
    let joko = uuid(&saved["members"][3]);
    sqlx::query("UPDATE residents SET religion = 'new', relationship = 'new' WHERE id = $1")
        .bind(joko)
        .execute(&h.pool)
        .await
        .unwrap();
    let kept = async || -> (i16, String, String) {
        sqlx::query_as("SELECT position, religion, relationship FROM residents WHERE id = $1")
            .bind(joko)
            .fetch_one(&h.pool)
            .await
            .unwrap()
    };
    let new = || "new".to_owned();
    // It reads as not filled in, and the answer says that it is not.
    let read = h.get(&path(&input), &admin).await.body;
    assert_eq!(read["members"][3]["religion"], Value::Null);
    assert_eq!(read["members"][3]["unknown_fields"], json!(["religion"]));
    assert_eq!(read["members"][0]["unknown_fields"], json!([]));

    // An earlier member goes.
    let mut form = h.form(&admin, &input["id"]).await;
    form["members"].as_array_mut().unwrap().remove(2);
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(kept().await, (3, new(), new()));

    // Another order.
    let mut form = h.form(&admin, &input["id"]).await;
    form["members"].as_array_mut().unwrap().swap(1, 2);
    let reply = h.put(&path(&input), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(kept().await, (2, new(), new()));
}

/// Demo data never reaches a server set to `real`, nor the other way.
#[sqlx::test]
async fn a_save_marks_what_the_database_holds(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    let saved = h.save(&h.admin().await, &family(&h).await).await;
    let real = Harness::with_mode(pool, ResidentData::Real).await;
    let reply = real.get(&path(&saved), &real.admin().await).await;
    assert_problem(&reply, StatusCode::FORBIDDEN, "resident_data_mode_mismatch");
}

/// A save waits for an RT that is being deactivated, and then refuses it.
#[sqlx::test]
async fn an_rt_closed_meanwhile_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut closing = h.pool.begin().await.unwrap();
    sqlx::query("UPDATE region_units SET is_active = false WHERE id = $1")
        .bind(h.rt(1, 3).await)
        .execute(&mut *closing)
        .await
        .unwrap();
    let input = family(&h).await;
    let (reply, ()) = tokio::join!(h.post(FAMILIES, &admin, input), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        closing.commit().await.unwrap();
    });
    assert_error(&reply, "rt_id", "rt_inactive");
}

/// Nobody joins a Family whose RT is closed, which only a direct write can
/// leave behind.
#[sqlx::test]
async fn a_transfer_into_a_closed_rt_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let from = h.save(&admin, &family(&h).await).await;
    let to = h.save(&admin, &neighbours(&h).await).await;
    sqlx::query("UPDATE region_units SET is_active = false WHERE id = $1")
        .bind(uuid(&json!({"id": to["place"]["rt_id"]})))
        .execute(&h.pool)
        .await
        .unwrap();
    let reply = transfer(&h, &admin, &from["members"][1], &from, &to, "relative").await;
    assert_error(&reply, "rt_id", "rt_inactive");
    let reply = h.get(&path(&from), &admin).await;
    assert_eq!(reply.body, from);
}

/// The RT is looked at before the Families are held, so a transfer waits for
/// one that is being closed and holds neither Family meanwhile.
#[sqlx::test]
async fn a_transfer_waits_for_an_rt_that_is_being_closed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let from = h.save(&admin, &family(&h).await).await;
    let to = h.save(&admin, &neighbours(&h).await).await;
    let mut closing = h.pool.begin().await.unwrap();
    sqlx::query("UPDATE region_units SET is_active = false WHERE id = $1")
        .bind(uuid(&json!({"id": to["place"]["rt_id"]})))
        .execute(&mut *closing)
        .await
        .unwrap();
    let (reply, ()) = tokio::join!(
        transfer(&h, &admin, &from["members"][1], &from, &to, "relative"),
        async {
            common::wait_for_a_lock_wait(&h.pool).await;
            sqlx::query("SELECT id FROM families FOR UPDATE NOWAIT")
                .execute(&mut *closing)
                .await
                .expect("the transfer holds no Family yet");
            closing.commit().await.unwrap();
        }
    );
    assert_error(&reply, "rt_id", "rt_inactive");
}

/// A NIK or family card number typed into free text would be shown and printed
/// unmasked (D-68, D-77).
#[sqlx::test]
async fn free_text_holds_no_number(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;

    for text in [
        CARD,
        "KK 9999990101200001 lama",
        "9999 9901 0120 0001",
        "999999.010120.0001",
        "999999-010120-0001",
        "99999901 - 01200001",
    ] {
        let mut input = family(&h).await;
        input["address"] = text.into();
        for field in ["name", "birth_place", "father_name", "mother_name", "notes"] {
            input["members"][1][field] = text.into();
        }
        let reply = h.post(FAMILIES, &admin, input).await;
        let expected: Vec<(String, String)> = [
            "address",
            "members.1.name",
            "members.1.birth_place",
            "members.1.father_name",
            "members.1.mother_name",
            "members.1.notes",
        ]
        .iter()
        .map(|field| ((*field).to_owned(), "number_in_text".to_owned()))
        .collect();
        let mut found = errors(&reply);
        found.sort();
        let mut expected = expected;
        expected.sort();
        assert_eq!(found, expected, "{text}");
        assert!(!reply.body.to_string().contains(text), "{}", reply.body);
    }

    // A telephone number, a house with its RT and RW, and 15 digits.
    let mut input = family(&h).await;
    input["address"] = "Jl. Melati 7 RT 003 RW 001".into();
    input["members"][0]["notes"] = "Telepon 0812-9999-0001, 999999010120000".into();
    input["members"][1]["notes"] = "99999901 dan 01200001".into();
    let saved = h.save(&admin, &input).await;

    let mut form = h.form(&admin, &saved["id"]).await;
    form["members"][0]["notes"] = SUTRISNO.into();
    let reply = h.put(&path(&saved), &admin, form).await;
    assert_error(&reply, "members.0.notes", "number_in_text");
}

/// `member` under the id its form made up for it.
fn known(id: Uuid, mut member: Value) -> Value {
    member["id"] = json!(id);
    member
}

/// Every recorded person of a Family, in order: id, name and NIK.
async fn people(h: &Harness, admin: &Session, id: &Value) -> Vec<(Uuid, String, Option<String>)> {
    h.form(admin, id).await["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|member| {
            (
                uuid(member),
                member["name"].as_str().unwrap().to_owned(),
                member["nik"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

fn person(id: Uuid, name: &str, nik: Option<&str>) -> (Uuid, String, Option<String>) {
    (id, name.to_owned(), nik.map(str::to_owned))
}

/// A save by another User, who starts from what is stored.
async fn change(h: &Harness, admin: &Session, id: &Value, edit: impl FnOnce(&mut Value)) {
    let mut form = h.form(admin, id).await;
    edit(&mut form);
    let reply = h.put(&path(&form), admin, form.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

/// Send `form` over whatever is stored now: "Simpan perubahan saya".
async fn keep_mine(h: &Harness, admin: &Session, mut form: Value) -> Reply {
    form["updated_at"] = h.form(admin, &form["id"]).await["updated_at"].clone();
    h.put(&path(&form), admin, form.clone()).await
}

/// The form makes up who is who, so that no save has to guess it.
#[sqlx::test]
async fn a_new_person_is_recorded_under_the_id_of_the_form(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let [a, b, c] = [Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4()];
    let mut input = family(&h).await;
    input["members"][0]["id"] = json!(a);
    input["members"][1]["id"] = json!(b);
    let saved = h.save(&admin, &input).await;
    assert_eq!(
        people(&h, &admin, &input["id"]).await,
        [
            person(a, "Sutrisno", Some(SUTRISNO)),
            person(b, "Wagiyem", Some(WAGIYEM))
        ]
    );

    // The same content is the same save only with the same people.
    let again = h.post(FAMILIES, &admin, input.clone()).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body, saved);
    let mut other = input.clone();
    other["members"][1]["id"] = json!(c);
    let reply = h.post(FAMILIES, &admin, other).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");

    // In an update too.
    let mut form = h.form(&admin, &input["id"]).await;
    add(&mut form, known(c, child("Budi")));
    let seen = entries(&h.pool).await.len();
    let reply = h.put(&path(&form), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(uuid(&reply.body["members"][2]), c);
    assert_eq!(
        trail(&h.pool, seen).await,
        [line("create", "resident", &[], &[c])]
    );

    // Nobody stands twice in one form.
    let mut twice = h.form(&admin, &input["id"]).await;
    add(&mut twice, known(c, child("Rini")));
    let reply = h.put(&path(&twice), &admin, twice).await;
    assert_error(&reply, "members.3.id", "invalid");
}

#[sqlx::test]
async fn a_person_removed_meanwhile_comes_back_as_themselves(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let wagiyem = uuid(&saved["members"][1]);
    let mine = h.form(&admin, &saved["id"]).await;
    change(&h, &admin, &saved["id"], |form| {
        form["members"].as_array_mut().unwrap().remove(1);
    })
    .await;
    let seen = entries(&h.pool).await.len();
    let reply = keep_mine(&h, &admin, mine).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["members"], saved["members"]);
    let trail = trail(&h.pool, seen).await;
    assert_eq!(
        trail.last(),
        Some(&line("create", "resident", &[], &[wagiyem]))
    );
}

#[sqlx::test]
async fn a_person_of_another_family_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let first = h.save(&admin, &family(&h).await).await;
    let taken = uuid(&first["members"][1]);
    let mut input = neighbours(&h).await;
    add(&mut input, known(taken, child("Budi")));
    let last = input["members"].as_array().unwrap().len() - 1;
    let field = format!("members.{last}.id");
    let reply = h.post(FAMILIES, &admin, input.clone()).await;
    assert_error(&reply, &field, "resident_elsewhere");

    input["members"][last]["id"] = Value::Null;
    h.save(&admin, &input).await;
    let mut form = h.form(&admin, &input["id"]).await;
    form["members"][last]["id"] = json!(taken);
    let reply = h.put(&path(&form), &admin, form).await;
    assert_error(&reply, &field, "resident_elsewhere");
    assert_eq!(h.get(&path(&first), &admin).await.body, first);
}

/// Two Families typed at once with the same two new people, in opposite order
/// and without a number: one is saved, the other gets an answer it can read.
#[sqlx::test]
async fn the_same_new_people_at_once_are_recorded_once(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    // The very first write holds back every other one by itself.
    h.save(&admin, &neighbours(&h).await).await;
    let [a, b] = [Uuid::new_v4(), Uuid::new_v4()];
    let mut one = family(&h).await;
    one["card_number"] = Value::Null;
    for (index, id) in [a, b].into_iter().enumerate() {
        one["members"][index]["id"] = json!(id);
        one["members"][index]["nik"] = Value::Null;
    }
    let mut two = one.clone();
    two["id"] = json!(Uuid::new_v4());
    two["members"].as_array_mut().unwrap().reverse();
    let gate = stop_before_the_second(&h).await;
    let (x, y, ()) = tokio::join!(
        h.post(FAMILIES, &admin, one),
        h.post(FAMILIES, &admin, two),
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            gate.commit().await.unwrap();
        },
    );
    let (saved, refused) = if x.status == StatusCode::CREATED {
        (x, y)
    } else {
        (y, x)
    };
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.body);
    assert_eq!(
        errors(&refused),
        ["members.0.id", "members.1.id"]
            .map(|field| (field.to_owned(), "resident_elsewhere".to_owned()))
    );
    // With the one of the first write.
    assert_eq!(count(&h.pool, "SELECT count(*) FROM residents").await, 3);
}

/// The checks cannot see a person whose transaction still runs. The insert
/// then meets their id, and must not write over them.
#[sqlx::test]
async fn a_person_saved_meanwhile_is_not_written_over(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let elsewhere = h.save(&admin, &neighbours(&h).await).await;
    let id = Uuid::new_v4();
    let mut running = h.pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO residents (id, family_id, position, name, sex, relationship)
         VALUES ($1, $2, 9, 'Budi', 'male', 'child')",
    )
    .bind(id)
    .bind(uuid(&elsewhere))
    .execute(&mut *running)
    .await
    .unwrap();
    let mut input = family(&h).await;
    input["members"][1]["id"] = json!(id);
    let (reply, ()) = tokio::join!(h.post(FAMILIES, &admin, input), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        running.commit().await.unwrap();
    });
    assert_error(&reply, "members.1.id", "resident_elsewhere");
    let name: String = sqlx::query_scalar("SELECT name FROM residents WHERE id = $1")
        .bind(id)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(name, "Budi");
}

/// A first save whose answer was lost had Sutrisno's NIK in Wagiyem's row.
#[sqlx::test]
async fn a_nik_typed_in_the_wrong_row_moves_nobody(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let [a, b] = [Uuid::new_v4(), Uuid::new_v4()];
    let mut input = family(&h).await;
    input["members"][0] = known(a, input["members"][0].clone());
    input["members"][1] = known(b, input["members"][1].clone());
    let right = input.clone();
    input["members"][0]["nik"] = Value::Null;
    input["members"][1]["nik"] = SUTRISNO.into();
    h.save(&admin, &input).await;

    let seen = entries(&h.pool).await.len();
    let reply = h.post(FAMILIES, &admin, right.clone()).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    let reply = keep_mine(&h, &admin, right).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        people(&h, &admin, &input["id"]).await,
        [
            person(a, "Sutrisno", Some(SUTRISNO)),
            person(b, "Wagiyem", Some(WAGIYEM))
        ]
    );
    let trail = trail(&h.pool, seen).await;
    for id in [a, b] {
        assert!(
            trail.contains(&line("update", "resident", &["nik"], &[id])),
            "{trail:?}"
        );
    }
    assert!(!trail.iter().any(|entry| entry.0 == "delete"), "{trail:?}");
}

#[sqlx::test]
async fn of_two_namesakes_the_one_left_out_goes(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let [first, second] = [Uuid::new_v4(), Uuid::new_v4()];
    let mut input = family(&h).await;
    add(&mut input, known(first, child("Siti")));
    add(&mut input, known(second, child("Siti")));
    h.save(&admin, &input).await;

    let mut mine = h.form(&admin, &input["id"]).await;
    mine["members"].as_array_mut().unwrap().remove(2);
    let seen = entries(&h.pool).await.len();
    let reply = h.put(&path(&mine), &admin, mine).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(uuid(&reply.body["members"][2]), second);
    assert_eq!(
        trail(&h.pool, seen).await,
        [line("delete", "resident", &[], &[first])]
    );
}

#[sqlx::test]
async fn swapped_niks_exchange_no_records(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    input["members"][0]["nik"] = WAGIYEM.into();
    input["members"][1]["nik"] = SUTRISNO.into();
    let saved = h.save(&admin, &input).await;
    let ids = [0, 1].map(|n| uuid(&saved["members"][n]));
    let mine = h.form(&admin, &input["id"]).await;
    change(&h, &admin, &input["id"], |form| {
        form["members"][0]["nik"] = SUTRISNO.into();
        form["members"][1]["nik"] = WAGIYEM.into();
    })
    .await;
    let seen = entries(&h.pool).await.len();
    let reply = keep_mine(&h, &admin, mine).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        people(&h, &admin, &input["id"]).await,
        [
            person(ids[0], "Sutrisno", Some(WAGIYEM)),
            person(ids[1], "Wagiyem", Some(SUTRISNO))
        ]
    );
    // Only the numbers changed, never whose record it is.
    let trail: Vec<_> = trail(&h.pool, seen)
        .await
        .into_iter()
        .filter(|entry| entry.0 != "reveal")
        .collect();
    assert_eq!(
        trail,
        ids.map(|id| line("update", "resident", &["nik"], &[id]))
    );
}

#[sqlx::test]
async fn a_new_namesake_inherits_no_record(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let [old, new] = [Uuid::new_v4(), Uuid::new_v4()];
    let mut input = family(&h).await;
    add(&mut input, known(old, child("Siti")));
    h.save(&admin, &input).await;
    let mut mine = h.form(&admin, &input["id"]).await;
    mine["members"][2] = known(new, child("Siti"));
    change(&h, &admin, &input["id"], |form| {
        form["address"] = "Jl. Kenanga 1".into();
    })
    .await;
    let seen = entries(&h.pool).await.len();
    let reply = keep_mine(&h, &admin, mine).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(uuid(&reply.body["members"][2]), new);
    let trail = trail(&h.pool, seen).await;
    for entry in [
        line("delete", "resident", &[], &[old]),
        line("create", "resident", &[], &[new]),
    ] {
        assert!(trail.contains(&entry), "{trail:?}");
    }
}

#[sqlx::test]
async fn a_nik_passed_on_takes_no_record_with_it(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    let ids = [0, 1].map(|n| uuid(&saved["members"][n]));
    let budi = Uuid::new_v4();
    let mut form = h.form(&admin, &saved["id"]).await;
    form["members"][1]["nik"] = Value::Null;
    let mut new = known(budi, child("Budi"));
    new["nik"] = WAGIYEM.into();
    add(&mut form, new);
    let seen = entries(&h.pool).await.len();
    let reply = h.put(&path(&form), &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        trail(&h.pool, seen).await,
        [
            line("update", "resident", &["nik"], &[ids[1]]),
            line("create", "resident", &[], &[budi]),
        ]
    );
    assert_eq!(
        people(&h, &admin, &saved["id"]).await,
        [
            person(ids[0], "Sutrisno", Some(SUTRISNO)),
            person(ids[1], "Wagiyem", None),
            person(budi, "Budi", Some(WAGIYEM)),
        ]
    );
}

/// Save `family` over what is stored, with its form changed.
async fn correct(v: &Village, family: &Value, edit: impl FnOnce(&mut Value)) -> Reply {
    let mut form = v.h.form(&v.admin, family).await;
    edit(&mut form);
    v.h.put(&path(&form), &v.admin, form.clone()).await
}

/// As [`correct`], which must succeed, and the recap agrees with it.
async fn corrected(v: &Village, family: &Value, edit: impl FnOnce(&mut Value)) -> Value {
    let reply = correct(v, family, edit).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    v.agrees().await;
    reply.body
}

/// When the sex and the citizenship of the member at `position` of the couple
/// were corrected, and whether the lock can still be undone.
async fn dates(v: &Village, position: i16) -> (Option<String>, Option<String>, bool) {
    let (sex, citizenship) = sqlx::query_as(
        "SELECT sex_corrected_on::text, citizenship_corrected_on::text FROM residents
         WHERE family_id::text = $1 AND position = $2",
    )
    .bind(v.couple["id"].as_str())
    .bind(position)
    .fetch_one(&v.h.pool)
    .await
    .unwrap();
    let status = "/api/admin/population/status";
    let status = v.h.get(status, &v.admin).await.body;
    (sex, citizenship, status["can_undo"].as_bool().unwrap())
}

/// What no recap counts can be corrected without a trace in it.
#[sqlx::test]
async fn a_family_is_corrected_after_the_lock(pool: PgPool) {
    let v = Village::new(pool).await;
    let skip = entries(&v.h.pool).await.len();
    let saved = corrected(&v, &v.couple["id"], |form| {
        form["address"] = "Jl. Melati 9".into();
        form["card_number"] = "9999990101200009".into();
        form["members"][2]["name"] = "Budiman".into();
        form["members"][2]["birth_date"] = "2010-05-04".into();
        form["members"].as_array_mut().unwrap().swap(1, 2);
    })
    .await;
    assert_eq!(saved["address"], "Jl. Melati 9");
    assert_eq!(saved["members"][1]["name"], "Budiman");
    assert_eq!(saved["members"][1]["birth_date"], "2010-05-04");
    assert_ne!(saved["updated_at"], v.couple["updated_at"]);
    let told: Vec<String> = entries(&v.h.pool).await[skip..]
        .iter()
        .map(|entry| entry.summary.clone())
        .collect();
    let revealed = "Revealed the numbers of a family";
    assert_eq!(told, [revealed, "Updated resident", "Updated family"]);
    assert_eq!(dates(&v, 2).await, (None, None, true));
    // The lock may still be undone, and then its RT has to be checked again.
    let changed = "SELECT count(*) FROM rt_checks WHERE changed_at > checked_at";
    assert_eq!(v.count(changed).await, 1);
}

/// Who heads a Family can change though nobody leaves it.
#[sqlx::test]
async fn a_family_gets_a_new_head_after_the_lock(pool: PgPool) {
    let v = Village::new(pool).await;
    let relationships = |head: &'static str, wife: &'static str| {
        move |form: &mut Value| {
            form["members"][0]["relationship"] = head.into();
            form["members"][1]["relationship"] = wife.into();
        }
    };
    for (head, wife, code) in [
        ("husband", "wife", "head_missing"),
        ("head", "head", "head_twice"),
    ] {
        let reply = correct(&v, &v.couple["id"], relationships(head, wife)).await;
        assert_error(&reply, "members", code);
    }
    corrected(&v, &v.couple["id"], relationships("husband", "head")).await;
    assert_eq!(
        v.members(&v.couple["id"]).await,
        [
            locked::line("Sutrisno", "active", "husband"),
            locked::line("Wagiyem", "active", "head"),
            locked::line("Budi", "active", "child"),
        ]
    );
    assert_eq!(dates(&v, 1).await, (None, None, true));
}

#[sqlx::test]
async fn a_correction_moves_nobody(pool: PgPool) {
    let v = Village::new(pool).await;
    let birth = v.record("births", &v.birth("2026-11-20").await).await;
    let couple = &v.couple["id"];
    let before = v.family(couple).await;
    let refused = async |edit: &dyn Fn(&mut Value), code: &str| {
        let reply = correct(&v, couple, edit).await;
        assert_problem(&reply, StatusCode::CONFLICT, code);
        reply
    };
    let members = |form: &mut Value, change: &dyn Fn(&mut Vec<Value>)| {
        change(form["members"].as_array_mut().unwrap());
    };
    // Someone is left out, added with and without an id, or another person.
    let fixed = "members_fixed";
    refused(&|form| members(form, &|all| drop(all.pop())), fixed).await;
    refused(&|form| members(form, &|all| all.push(child("Tono"))), fixed).await;
    refused(&|form| form["members"][2]["id"] = Value::Null, fixed).await;
    refused(
        &|form| form["members"][2]["id"] = json!(Uuid::new_v4()),
        fixed,
    )
    .await;
    let kartini = &v.alone["members"][0]["id"];
    refused(&|form| form["members"][2]["id"] = kartini.clone(), fixed).await;
    let sutrisno = &v.couple["members"][0]["id"];
    refused(&|form| form["members"][2]["id"] = sutrisno.clone(), fixed).await;
    let rt = v.h.rt(1, 1).await;
    refused(&|form| form["rt_id"] = json!(rt), "use_a_move").await;
    // Sari's comes from her Birth; the others' is typed.
    let reply = refused(
        &|form| form["members"][3]["birth_date"] = "2026-11-19".into(),
        "birth_date_of_event",
    )
    .await;
    assert_eq!(
        reply.body["about"],
        json!({
            "change_id": birth["id"], "date": "2026-11-20",
            "resident_ids": [before["members"][3]["id"]],
        })
    );
    // The recap needs both of everyone.
    for field in ["birth_date", "citizenship"] {
        let reply = correct(&v, couple, |form| form["members"][1][field] = Value::Null).await;
        assert_error(&reply, &format!("members.1.{field}"), "required");
    }
    // An older copy is told first, whatever is in it.
    let reply = correct(&v, couple, |form| {
        form["updated_at"] = v.couple["updated_at"].clone();
        form["rt_id"] = json!(rt);
    })
    .await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    assert_eq!(v.family(couple).await, before);

    // Everything else about Sari can be corrected, and she gets her name.
    let saved = corrected(&v, couple, |form| {
        form["members"][3]["name"] = "Sari Dewi".into();
        form["members"][3]["sex"] = "male".into();
    })
    .await;
    assert_eq!(saved["members"][3]["name"], "Sari Dewi");
    // A Birth that was voided dates nothing any more.
    v.run(
        "UPDATE population_changes SET voided_at = now(), voided_by = recorded_by,
             void_reason = 'Salah ketik', void_seq = nextval('population_change_seq')",
    )
    .await;
    let reply = correct(&v, couple, |form| {
        form["members"][3]["birth_date"] = "2026-11-19".into();
    })
    .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

/// Nobody came, changed Family, died or left before they were born, whichever of
/// the two is typed last.
#[sqlx::test]
async fn a_corrected_birth_date_is_before_what_happened(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let born = async |family: &Value, member: usize, on: &str| {
        correct(&v, family, |form| {
            form["members"][member]["birth_date"] = on.into();
        })
        .await
    };
    let arrived = v
        .record("arrivals", &v.arrival(2, "2026-11-10").await)
        .await;
    let tini = &arrived["families"][0]["family"]["id"];
    let death = v.death(&v.couple, 1, "2026-11-10").await;
    v.record("deaths", &death).await;
    // Budi joins Kartini and dies later; the first of the two counts.
    let read = async |family: &Value| {
        let now = v.family(family).await;
        json!({"family": now["id"], "updated_at": now["updated_at"]})
    };
    let regroup = json!({
        "header": header("2026-11-10"),
        "target": {"existing": read(alone).await},
        "movers": [{"resident": v.couple["members"][2]["id"], "relationship": "relative"}],
        "sources": [read(couple).await],
    });
    v.record("regroups", &regroup).await;
    let death = v.death(&v.alone, 1, "2026-11-15").await;
    v.record("deaths", &death).await;

    // Tini, Wagiyem and Budi.
    for (family, member) in [(tini, 0), (couple, 1), (alone, 1)] {
        let reply = born(family, member, "2026-11-11").await;
        let field = format!("members.{member}.birth_date");
        assert_error(&reply, &field, "invalid");
        let reply = born(family, member, "2026-11-10").await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    // Nothing happened to Kartini, whose Family Budi joined.
    let reply = born(alone, 0, "2026-11-11").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    // Nor to anyone in a change that was voided.
    v.run(
        "UPDATE population_changes SET voided_at = now(), voided_by = recorded_by,
             void_reason = 'Salah ketik', void_seq = nextval('population_change_seq')
         WHERE kind = 'arrival'",
    )
    .await;
    let reply = born(tini, 0, "2026-11-11").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[sqlx::test]
async fn a_corrected_sex_or_citizenship_counts_from_that_day(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let couple = v.couple["id"].clone();
    let sex = |sex: &'static str| move |form: &mut Value| form["members"][1]["sex"] = sex.into();
    let quiet = [
        row("2026-11 Mawar", [3, 0, 0, 0, 0, 3]),
        row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
    ];
    assert_eq!(dates(&v, 2).await, (None, None, true));
    corrected(&v, &couple, sex("male")).await;
    let on = |date: &str| Some(date.to_owned());
    assert_eq!(dates(&v, 2).await, (on("2026-11-25"), None, false));
    // Out under the old value, in under the new one.
    assert_eq!(v.rows().await[0], row("2026-11 Mawar", [3, 0, 1, 0, 1, 3]));
    // Back to what the Baseline has: as if nothing was.
    corrected(&v, &couple, sex("female")).await;
    assert_eq!(v.rows().await, quiet);
    assert!(
        v.months().await[0]
            .rows
            .values()
            .all(|row| row.notes.is_empty())
    );

    // 1 December, 00:30 in the Village.
    v.later(datetime!(2026-11-30 17:30 UTC)).await;
    corrected(&v, &couple, |form| {
        form["members"][1]["citizenship"] = "wna".into();
    })
    .await;
    assert_eq!(
        dates(&v, 2).await,
        (on("2026-11-25"), on("2026-12-01"), false)
    );
    let rows = v.rows().await;
    assert_eq!(rows[..2], quiet);
    assert_eq!(rows[2], row("2026-12 Mawar", [3, 0, 1, 0, 1, 3]));
    // Another correction leaves both dates alone.
    v.later(datetime!(2026-12-02 03:00 UTC)).await;
    corrected(&v, &couple, |form| {
        form["members"][1]["name"] = "Wagiyah".into();
    })
    .await;
    assert_eq!(
        dates(&v, 2).await,
        (on("2026-11-25"), on("2026-12-01"), false)
    );
}

/// Before the lock every form can say anything, and no recap follows it.
#[sqlx::test]
async fn a_correction_before_the_lock_is_not_dated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let saved = h.save(&admin, &family(&h).await).await;
    change(&h, &admin, &saved["id"], |form| {
        form["members"][1]["sex"] = "male".into();
        form["members"][1]["citizenship"] = "wna".into();
        form["members"][1]["birth_date"] = Value::Null;
    })
    .await;
    let dated = "SELECT count(*) FROM residents
                 WHERE num_nonnulls(sex_corrected_on, citizenship_corrected_on) > 0";
    assert_eq!(count(&h.pool, dated).await, 0);
    let changed = "SELECT count(*) FROM population_state WHERE first_change_at IS NOT NULL";
    assert_eq!(count(&h.pool, changed).await, 0);
}

/// A NIK found later lets someone who left come back as themselves, and a
/// mistyped card number keeps nobody else from theirs.
#[sqlx::test]
async fn a_family_that_nobody_lives_in_is_corrected(pool: PgPool) {
    let v = Village::new(pool).await;
    v.record("departures", &v.departure(&v.alone, "2026-11-20").await)
        .await;
    v.run("UPDATE region_units SET is_active = false WHERE level = 'rt' AND number = 1")
        .await;
    let saved = corrected(&v, &v.alone["id"], |form| {
        form["members"][0]["nik"] = "9999991708900003".into();
    })
    .await;
    assert!(saved["members"][0]["nik_masked"].is_string());
    assert_eq!(saved["members"][0]["state"], "left");

    // Everyone of the couple's goes to a new card, so theirs holds nobody.
    let now = v.family(&v.couple["id"]).await;
    let movers: Vec<Value> = now["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| json!({"resident": one["id"], "relationship": one["relationship"]}))
        .collect();
    let new = json!({"id": Uuid::new_v4(), "rt_id": v.h.rt(1, 2).await});
    let form = json!({
        "header": header("2026-11-20"), "target": {"new": new}, "movers": movers,
        "sources": [{"family": now["id"], "updated_at": now["updated_at"]}],
    });
    v.record("regroups", &form).await;
    let saved = corrected(&v, &v.couple["id"], |form| {
        form["card_number"] = Value::Null;
    })
    .await;
    assert_eq!(saved["members"], json!([]));
    assert_eq!(saved["card_number_masked"], Value::Null);
}

/// Of two Users with the same Family open, one is told to load it again.
#[sqlx::test]
async fn a_correction_and_a_death_at_once(pool: PgPool) {
    let v = Village::new(pool).await;
    let death = v.death(&v.couple, 2, "2026-11-20").await;
    let mut form = v.h.form(&v.admin, &v.couple["id"]).await;
    form["members"][2]["sex"] = "female".into();
    let path = path(&form);
    let (death, correction) = tokio::join!(
        v.send("deaths", &death),
        v.h.put(&path, &v.admin, form.clone())
    );
    let (saved, told) = if death.status == StatusCode::CREATED {
        ((death, StatusCode::CREATED), correction)
    } else {
        ((correction, StatusCode::OK), death)
    };
    assert_eq!(saved.0.status, saved.1, "{}", saved.0.body);
    assert_problem(&told, StatusCode::CONFLICT, "stale_write");
    v.agrees().await;
}
