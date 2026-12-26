mod common;
mod population_harness;

use axum::http::{Method, StatusCode};
use population_harness::{FAMILIES, Harness, Session, add, assert_problem, child, family};
use pranata::access::Permission;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const PROGRESS: &str = "/api/admin/population/progress";

fn rt_path(rt: &Value, rest: &str) -> String {
    format!("/api/admin/population/rts/{}/{rest}", rt.as_str().unwrap())
}

/// The example Family with everyone's citizenship known, and a Family whose
/// head has only a name and a sex, both at RT 3 of RW 1.
async fn two_families(h: &Harness, session: &Session) -> (Value, Value) {
    let mut example = family(h).await;
    for member in example["members"].as_array_mut().unwrap() {
        member["citizenship"] = "wni".into();
    }
    let bare = json!({
        "id": Uuid::new_v4(),
        "rt_id": h.rt(1, 3).await,
        "members": [{"name": "Kartini", "sex": "female", "relationship": "head"}],
    });
    (
        h.save(session, &example).await,
        h.save(session, &bare).await,
    )
}

/// The progress of the RT with `id`.
async fn progress_of(h: &Harness, session: &Session, id: &Value) -> Value {
    let reply = h.get(PROGRESS, session).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body["rts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|rt| rt["place"]["rt_id"] == *id)
        .unwrap()
        .clone()
}

async fn set_check(h: &Harness, session: &Session, rt: &Value, checked: bool) {
    let reply = h
        .put(&rt_path(rt, "check"), session, json!({"checked": checked}))
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
}

async fn families_of(h: &Harness, session: &Session, rt: &Value) -> Vec<Value> {
    let reply = h.get(&rt_path(rt, "families"), session).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    reply.body.as_array().unwrap().clone()
}

#[sqlx::test]
async fn progress_counts_what_is_missing(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, _) = two_families(&h, &admin).await;

    let body = h.get(PROGRESS, &admin).await.body;
    assert_eq!(
        (&body["families"], &body["residents"]),
        (&json!(2), &json!(3))
    );
    let rts: Vec<Value> = body["rts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rt| {
            json!([
                rt["place"]["hamlet"],
                rt["place"]["rw"],
                rt["place"]["rt"],
                rt["families"],
                rt["residents"],
            ])
        })
        .collect();
    assert_eq!(
        rts,
        [
            json!(["Mawar", 1, 1, 0, 0]),
            json!(["Mawar", 1, 2, 0, 0]),
            json!(["Mawar", 1, 3, 2, 3]),
            json!(["Melati", 2, 1, 0, 0]),
        ]
    );
    let third = progress_of(&h, &admin, &example["place"]["rt_id"]).await;
    assert_eq!(
        third["missing"],
        json!({
            "birth_date": 1, "citizenship": 1, "nik": 1, "card_number": 1,
            "marital_status": 3,
        })
    );
    assert_eq!(third["checked_at"], Value::Null);
    assert_eq!(third["changed_since_check"], false);
}

#[sqlx::test]
async fn the_families_of_an_rt_are_named_by_address_and_head(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, bare) = two_families(&h, &admin).await;
    let rt = &example["place"]["rt_id"];

    let rows = families_of(&h, &admin, rt).await;
    // A Family without an address comes last.
    assert_eq!(
        rows,
        [
            json!({
                "id": example["id"], "head_name": "Sutrisno", "place": example["place"],
                "address": "Jl. Melati 7", "card_number_masked": example["card_number_masked"],
                "members": 2, "changed_since_check": false,
            }),
            json!({
                "id": bare["id"], "head_name": "Kartini", "place": bare["place"],
                "address": null, "card_number_masked": null,
                "members": 1, "changed_since_check": false,
            }),
        ]
    );

    let none = h
        .get(&rt_path(&json!(Uuid::nil()), "families"), &admin)
        .await;
    assert_problem(&none, StatusCode::NOT_FOUND, "region_unit_not_found");
}

/// What the RT shows as changed: its own flag and the heads of the changed
/// Families.
async fn changed(h: &Harness, session: &Session, rt: &Value) -> (bool, Vec<String>) {
    let heads = families_of(h, session, rt)
        .await
        .iter()
        .filter(|row| row["changed_since_check"] == true)
        .map(|row| row["head_name"].as_str().unwrap().to_owned())
        .collect();
    let rt = progress_of(h, session, rt).await;
    (rt["changed_since_check"].as_bool().unwrap(), heads)
}

#[sqlx::test]
async fn a_change_after_the_tick_shows(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, bare) = two_families(&h, &admin).await;
    let rt = example["place"]["rt_id"].clone();
    let other_rt = json!(h.rt(2, 1).await);
    let unchanged = (false, Vec::new());

    set_check(&h, &admin, &rt, true).await;
    let ticked = progress_of(&h, &admin, &rt).await;
    assert!(ticked["checked_at"].is_string(), "{ticked}");
    assert_eq!(changed(&h, &admin, &rt).await, unchanged);

    // A save that changes nothing is no change.
    let path = format!("{FAMILIES}/{}", example["id"].as_str().unwrap());
    let mut form = h.form(&admin, &example["id"]).await;
    let reply = h.put(&path, &admin, form.clone()).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(changed(&h, &admin, &rt).await, unchanged);

    form["members"][1]["name"] = "Wagiyem Sari".into();
    let reply = h.put(&path, &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        changed(&h, &admin, &rt).await,
        (true, vec!["Sutrisno".to_owned()])
    );
    set_check(&h, &admin, &rt, true).await;
    assert_eq!(changed(&h, &admin, &rt).await, unchanged);

    // Added.
    let mut third = family(&h).await;
    third["card_number"] = Value::Null;
    third["members"] = json!([{"name": "Darmi", "sex": "female", "relationship": "head"}]);
    let third = h.save(&admin, &third).await;
    assert_eq!(
        changed(&h, &admin, &rt).await,
        (true, vec!["Darmi".to_owned()])
    );

    // Deleted: no Family is left to mark, but the RT says so.
    set_check(&h, &admin, &rt, true).await;
    let path = format!("{FAMILIES}/{}", third["id"].as_str().unwrap());
    let reply = h.delete(&path, &admin, json!({})).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(changed(&h, &admin, &rt).await, (true, Vec::new()));

    // Transferred out to a Family of another RT, which has its own tick.
    let mut away = family(&h).await;
    away["rt_id"] = other_rt.clone();
    away["card_number"] = Value::Null;
    away["members"] = json!([{"name": "Joko", "sex": "male", "relationship": "head"}]);
    let away = h.save(&admin, &away).await;
    set_check(&h, &admin, &rt, true).await;
    set_check(&h, &admin, &other_rt, true).await;
    let left = h.form(&admin, &example["id"]).await;
    let reply = h
        .post(
            &format!(
                "/api/admin/population/residents/{}/transfer",
                left["members"][1]["id"].as_str().unwrap()
            ),
            &admin,
            json!({
                "family_id": away["id"], "relationship": "relative",
                "updated_at": left["updated_at"],
            }),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        changed(&h, &admin, &rt).await,
        (true, vec!["Sutrisno".to_owned()])
    );
    assert_eq!(
        changed(&h, &admin, &other_rt).await,
        (true, vec!["Joko".to_owned()])
    );

    // Moved to another RT: both say so.
    set_check(&h, &admin, &rt, true).await;
    set_check(&h, &admin, &other_rt, true).await;
    let path = format!("{FAMILIES}/{}", bare["id"].as_str().unwrap());
    let mut form = h.form(&admin, &bare["id"]).await;
    form["rt_id"] = other_rt.clone();
    let reply = h.put(&path, &admin, form).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(changed(&h, &admin, &rt).await, (true, Vec::new()));
    assert_eq!(
        changed(&h, &admin, &other_rt).await,
        (true, vec!["Kartini".to_owned()])
    );

    set_check(&h, &admin, &rt, false).await;
    let cleared = progress_of(&h, &admin, &rt).await;
    assert_eq!(cleared["checked_at"], Value::Null);
    assert_eq!(cleared["changed_since_check"], false);
}

#[sqlx::test]
async fn an_rt_without_families_cannot_be_ticked(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let empty = json!(h.rt(1, 1).await);
    let reply = h
        .put(&rt_path(&empty, "check"), &admin, json!({"checked": true}))
        .await;
    assert_problem(&reply, StatusCode::CONFLICT, "rt_without_families");
    // There is nothing to clear either, and that is no error.
    set_check(&h, &admin, &empty, false).await;

    let reply = h
        .put(
            &rt_path(&json!(Uuid::nil()), "check"),
            &admin,
            json!({"checked": true}),
        )
        .await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "region_unit_not_found");
}

#[sqlx::test]
async fn a_tick_is_recorded_and_refused_once_locked(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, _) = two_families(&h, &admin).await;
    let rt = &example["place"]["rt_id"];
    set_check(&h, &admin, rt, true).await;
    set_check(&h, &admin, rt, false).await;
    // Clearing what is not ticked leaves no trace.
    set_check(&h, &admin, rt, false).await;
    let entries: Vec<(String, String, String)> = sqlx::query_as(
        "SELECT action, object_id, summary FROM audit_entries
         WHERE object_type = 'rt_check' ORDER BY id",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap();
    let rt_id = rt.as_str().unwrap().to_owned();
    assert_eq!(
        entries,
        [
            (
                "update".to_owned(),
                rt_id.clone(),
                "Checked an RT on paper".to_owned()
            ),
            (
                "update".to_owned(),
                rt_id,
                "Cleared the check of an RT".to_owned()
            ),
        ]
    );

    h.lock_baseline().await;
    let reply = h
        .put(&rt_path(rt, "check"), &admin, json!({"checked": true}))
        .await;
    assert_problem(&reply, StatusCode::CONFLICT, "population_locked");
    let reader = h.session(&[Permission::ResidentRead]).await;
    let reply = h.get(PROGRESS, &reader).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

/// A save still running when the tick arrives would otherwise commit after it
/// without marking the RT: it found no tick to mark.
#[sqlx::test]
async fn a_tick_waits_for_a_running_save(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let (example, _) = two_families(&h, &admin).await;
    let rt = example["place"]["rt_id"].clone();
    let path = rt_path(&rt, "check");
    let rt_id: Uuid = rt.as_str().unwrap().parse().unwrap();
    let family_id: Uuid = example["id"].as_str().unwrap().parse().unwrap();

    // What a new Family holds (its RT), and what a change of one holds.
    for (lock, id) in [
        ("SELECT 1 FROM region_units WHERE id = $1 FOR SHARE", rt_id),
        ("SELECT 1 FROM families WHERE id = $1 FOR UPDATE", family_id),
    ] {
        let mut save = h.pool.begin().await.unwrap();
        sqlx::query(lock)
            .bind(id)
            .execute(&mut *save)
            .await
            .unwrap();
        let tick = h.call(
            Method::PUT,
            &path,
            Some(&admin),
            Some(json!({"checked": true})),
        );
        let release = async {
            common::wait_for_a_lock_wait(&h.pool).await;
            save.commit().await.unwrap();
        };
        let (reply, ()) = tokio::join!(tick, release);
        assert_eq!(
            reply.status,
            StatusCode::NO_CONTENT,
            "{lock}: {}",
            reply.body
        );
    }
}

#[sqlx::test]
async fn members_who_left_are_not_counted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let mut input = family(&h).await;
    add(&mut input, child("Budi"));
    let saved = h.save(&admin, &input).await;
    sqlx::query("UPDATE residents SET state = 'died' WHERE name = 'Budi'")
        .execute(&h.pool)
        .await
        .unwrap();

    let rt = &saved["place"]["rt_id"];
    assert_eq!(progress_of(&h, &admin, rt).await["residents"], 2);
    assert_eq!(families_of(&h, &admin, rt).await[0]["members"], 2);
}

#[sqlx::test]
async fn house_numbers_are_ordered_as_numbers(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.admin().await;
    let rt = json!(h.rt(1, 3).await);
    for address in [
        "Jl. Melati 10",
        "jl. melati 7",
        "Jl. Anggrek 12",
        "Jl. Melati 7A",
        "Jl. Melati 2",
    ] {
        let family = json!({
            "id": Uuid::new_v4(), "rt_id": rt, "address": address,
            "members": [{"name": "Kartini", "sex": "female", "relationship": "head"}],
        });
        h.save(&admin, &family).await;
    }

    let addresses: Vec<Value> = families_of(&h, &admin, &rt)
        .await
        .iter()
        .map(|row| row["address"].clone())
        .collect();
    assert_eq!(
        addresses,
        [
            "Jl. Anggrek 12",
            "Jl. Melati 2",
            "jl. melati 7",
            "Jl. Melati 7A",
            "Jl. Melati 10",
        ]
    );
}
