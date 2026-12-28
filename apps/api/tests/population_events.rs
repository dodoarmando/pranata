//! Births, deaths, arrivals and departures after the lock (D-68, D-69, D-72,
//! D-80, D-81, D-92).

mod common;
mod population_harness;

use axum::http::StatusCode;
use population_harness::{
    BASELINE, CARD, FAMILIES, SUTRISNO, WAGIYEM, assert_problem,
    locked::{
        CHANGES, Village, assert_error, assert_too_early, header, line, person, repeats, row,
    },
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::datetime;
use uuid::Uuid;

const STATUS: &str = "/api/admin/population/status";
const LOOKUP: &str = "/api/admin/population/residents/lookup";
/// Nobody has it until a test gives it to someone.
const NEWCOMER: &str = "9999991708900003";

#[sqlx::test]
async fn a_birth_adds_one_child(pool: PgPool) {
    let v = Village::new(pool).await;
    let mut birth = v.birth("2026-11-20").await;
    birth["child"]["name"] = "  ".into();
    birth["child"]["birth_place"] = "Pekanbaru".into();
    birth["child"]["mother_name"] = "Wagiyem".into();
    let change = v.record("births", &birth).await;

    let now = v.family(&v.couple["id"]).await;
    let sari = &now["members"][3];
    assert_eq!(now["members"].as_array().unwrap().len(), 4);
    for (field, expected) in [
        ("name", "Belum bernama"),
        ("state", "active"),
        ("relationship", "child"),
        ("birth_date", "2026-11-20"),
        ("birth_place", "Pekanbaru"),
        ("mother_name", "Wagiyem"),
    ] {
        assert_eq!(sari[field], expected, "{field}");
    }
    assert_ne!(now["updated_at"], v.couple["updated_at"]);
    assert_eq!(
        change["people"],
        json!([{
            "id": sari["id"], "name": "Belum bernama", "before": null,
            "after": {"family": now["id"], "state": "active", "relationship": "child"},
            "entry_voided": false,
        }])
    );
    assert_eq!(change["kind"], "birth");
    assert_eq!(change["happened_on"], "2026-11-20");

    // What a birth has to say.
    let changed = async |edit: &dyn Fn(&mut Value)| {
        let mut birth = v.birth("2026-11-20").await;
        edit(&mut birth);
        v.send("births", &birth).await
    };
    let reply = changed(&|b| b["child"]["citizenship"] = Value::Null).await;
    assert_error(&reply, "child.citizenship", "required");
    let reply = changed(&|b| b["child"]["sex"] = Value::Null).await;
    assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");
    let reply = changed(&|b| b["child"]["relationship"] = "head".into()).await;
    assert_error(&reply, "members", "head_twice");
    let reply = changed(&|b| b["child"]["birth_date"] = "2026-11-19".into()).await;
    assert_error(&reply, "child.birth_date", "invalid");
    for (nik, code) in [
        (SUTRISNO, "nik_taken"),
        (CARD, "nik_is_card_number"),
        ("99", "nik_format"),
    ] {
        let reply = changed(&|b| b["child"]["nik"] = nik.into()).await;
        assert_error(&reply, "child.nik", code);
    }
    // An id that someone has would write over them.
    for recorded in [&v.couple["members"][2]["id"], &v.alone["members"][0]["id"]] {
        let reply = changed(&|b| b["child"]["id"] = recorded.clone()).await;
        assert_error(&reply, "child.id", "resident_elsewhere");
    }
    let reply = changed(&|b| b["updated_at"] = v.couple["updated_at"].clone()).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    let reply = changed(&|b| b["family"] = json!(Uuid::new_v4())).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "family_not_found");
    assert_eq!(v.count("SELECT count(*) FROM population_changes").await, 1);
}

/// The answer to the first save was lost, or the User pressed twice.
#[sqlx::test]
async fn a_repeated_save_is_one_event(pool: PgPool) {
    let v = Village::new(pool).await;
    let birth = v.birth("2026-11-20").await;
    repeats(&v, "births", &birth, 5).await;
    let joining = v
        .joining("2026-11-20", json!([person("Tini", "relative")]))
        .await;
    repeats(&v, "arrivals", &joining, 6).await;
    let death = v.death(&v.alone, 0, "2026-11-20").await;
    repeats(&v, "deaths", &death, 5).await;
    let mut departure = v.departure(&v.couple, "2026-11-20").await;
    departure["residents"] = json!([v.couple["members"][2]["id"]]);
    repeats(&v, "departures", &departure, 4).await;

    // The Family changed since, so these forms are out of date; they are still
    // the saves that made their change.
    for (kind, body) in [("births", &birth), ("arrivals", &joining)] {
        let reply = v.send(kind, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{kind}: {}", reply.body);
        assert_eq!(reply.body["id"], body["header"]["id"], "{kind}");
    }
    assert_eq!(v.count("SELECT count(*) FROM population_changes").await, 4);
}

#[sqlx::test]
async fn a_death_asks_for_a_head(pool: PgPool) {
    let v = Village::new(pool).await;
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let mut death = v.death(&v.couple, 0, "2026-11-20").await;
    let reply = v.send("deaths", &death).await;
    assert_problem(&reply, StatusCode::UNPROCESSABLE_ENTITY, "new_head_needed");

    let new_head = json!({
        "family": v.couple["id"], "updated_at": v.couple["updated_at"], "head": wagiyem,
        "relationships": [{"resident": budi, "relationship": "child"}],
    });
    let with = async |edit: &dyn Fn(&mut Value)| {
        let mut death = v.death(&v.couple, 0, "2026-11-20").await;
        death["new_head"] = new_head.clone();
        edit(&mut death["new_head"]);
        v.send("deaths", &death).await
    };
    let relationship = |resident: &Value, relationship: &str| json!({"resident": resident, "relationship": relationship});
    // The one who dies, and someone of another Family.
    for head in [sutrisno, &v.alone["members"][0]["id"]] {
        let reply = with(&|new| new["head"] = head.clone()).await;
        assert_error(&reply, "new_head.head", "invalid");
    }
    let reply = with(&|new| new["family"] = v.alone["id"].clone()).await;
    assert_error(&reply, "new_head.family", "invalid");
    let reply = with(&|new| new["updated_at"] = v.alone["updated_at"].clone()).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    for (relationships, code) in [
        (json!([]), "required"),
        (json!([relationship(budi, "head")]), "head_twice"),
        (
            json!([relationship(budi, "child"), relationship(budi, "child")]),
            "invalid",
        ),
        (
            json!([
                relationship(budi, "child"),
                relationship(sutrisno, "husband")
            ]),
            "invalid",
        ),
    ] {
        let reply = with(&|new| new["relationships"] = relationships.clone()).await;
        assert_error(&reply, "new_head.relationships", code);
    }

    death["new_head"] = new_head;
    let change = v.record("deaths", &death).await;
    assert_eq!(change["place"], "RSUD");
    assert_eq!(
        v.members(&v.couple["id"]).await,
        [
            line("Sutrisno", "died", "head"),
            line("Wagiyem", "active", "head"),
            line("Budi", "active", "child"),
        ]
    );
    // What a void puts back. Budi stayed the child.
    let stored: Vec<(Uuid, String, String, String, String, i16)> = sqlx::query_as(
        "SELECT resident_id, state_before, state_after, relationship_before,
                relationship_after, position_before
         FROM population_change_residents ORDER BY position_before",
    )
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let row = |id: &Value, after: &str, was: &str, position: i16| {
        let id = id.as_str().unwrap().parse::<Uuid>().unwrap();
        let [active, after, was, head] = ["active", after, was, "head"].map(str::to_owned);
        (id, active, after, was, head, position)
    };
    assert_eq!(
        stored,
        [
            row(sutrisno, "died", "head", 1),
            row(wagiyem, "active", "wife", 2),
        ]
    );

    // They died already.
    let reply = v
        .send("deaths", &v.death(&v.couple, 0, "2026-11-21").await)
        .await;
    assert_problem(&reply, StatusCode::CONFLICT, "resident_not_active");
    // A child goes and the head stays, so nobody is asked for.
    let mut death = v.death(&v.couple, 2, "2026-11-21").await;
    death["new_head"] = json!({
        "family": v.couple["id"], "updated_at": death["updated_at"], "head": wagiyem,
        "relationships": [],
    });
    let reply = v.send("deaths", &death).await;
    assert_error(&reply, "new_head", "invalid");
    death["new_head"] = Value::Null;
    v.record("deaths", &death).await;
    // The last member's death needs no head either.
    let last = v.death(&v.couple, 1, "2026-11-22").await;
    v.record("deaths", &last).await;
    let mut nobody = last;
    nobody["header"] = header("2026-11-22");
    nobody["resident"] = json!(Uuid::new_v4());
    let reply = v.send("deaths", &nobody).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "resident_not_found");
}

#[sqlx::test]
async fn a_departure_of_some_and_of_all(pool: PgPool) {
    let v = Village::new(pool).await;
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let mut some = v.departure(&v.couple, "2026-11-20").await;
    for (residents, code) in [
        (json!([]), "required"),
        (json!([budi, budi]), "invalid"),
        (json!([v.alone["members"][0]["id"]]), "invalid"),
    ] {
        some["residents"] = residents;
        assert_error(&v.send("departures", &some).await, "residents", code);
    }
    some["residents"] = json!([sutrisno, wagiyem]);
    let reply = v.send("departures", &some).await;
    assert_problem(&reply, StatusCode::UNPROCESSABLE_ENTITY, "new_head_needed");
    some["new_head"] = json!({
        "family": v.couple["id"], "updated_at": v.couple["updated_at"], "head": budi,
        "relationships": [],
    });
    let change = v.record("departures", &some).await;
    assert_eq!(change["place"], "Pekanbaru");
    assert_eq!(
        v.members(&v.couple["id"]).await,
        [
            line("Sutrisno", "left", "head"),
            line("Wagiyem", "left", "wife"),
            line("Budi", "active", "head"),
        ]
    );
    // Someone who left cannot leave once more.
    let mut again = v.departure(&v.couple, "2026-11-21").await;
    again["residents"] = json!([sutrisno]);
    assert_error(&v.send("departures", &again).await, "residents", "invalid");

    let all = v.departure(&v.couple, "2026-11-21").await;
    v.record("departures", &all).await;
    assert_eq!(v.count("SELECT count(*) FROM families").await, 2);
    let rt = v.couple["place"]["rt_id"].as_str().unwrap();
    let listed = format!("/api/admin/population/rts/{rt}/families");
    let reply = v.h.get(&listed, &v.admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body, json!([]));
    let search = format!("{FAMILIES}/search");
    let reply = v.h.post(&search, &v.admin, json!({"filter": {}})).await;
    assert_eq!(reply.body["total"], 1, "{}", reply.body);
    assert_eq!(reply.body["families"][0]["id"], v.alone["id"]);
}

#[sqlx::test]
async fn an_arrival_joins_or_founds_a_family(pool: PgPool) {
    let v = Village::new(pool).await;
    let mut founding = v.arrival(2, "2026-11-10").await;
    founding["family"]["new"]["card_number"] = "9999990101200002".into();
    founding["family"]["new"]["address"] = "Jl. Kenanga 2".into();
    let mut tono = person("Tono", "child");
    tono["nik"] = NEWCOMER.into();
    founding["family"]["new"]["members"]
        .as_array_mut()
        .unwrap()
        .push(tono);
    let change = v.record("arrivals", &founding).await;
    assert_eq!(change["place"], "Dumai");
    let id = &founding["family"]["new"]["id"];
    assert_eq!(change["families"][0]["family"]["id"], *id);
    assert_eq!(change["families"][0]["created"], true);
    assert_eq!(change["families"][0]["place_before"], Value::Null);
    assert_eq!(change["families"][0]["place_after"]["rt"], 2);
    let founded = v.family(id).await;
    assert_eq!(founded["address"], "Jl. Kenanga 2");
    assert_eq!(founded["place"]["rt"], 2);
    assert_eq!(
        v.members(id).await,
        [
            line("Tini", "active", "head"),
            line("Tono", "active", "child")
        ]
    );

    let joining = v
        .joining("2026-11-10", json!([person("Tuti", "relative")]))
        .await;
    let change = v.record("arrivals", &joining).await;
    assert_eq!(change["families"][0]["created"], false);
    assert_eq!(change["families"][0]["place_after"], Value::Null);
    let last = v.members(&v.couple["id"]).await.pop().unwrap();
    assert_eq!(last, line("Tuti", "active", "relative"));

    // The recap needs both of everyone who enters.
    for field in ["birth_date", "citizenship"] {
        let mut incomplete = person("Tuti", "relative");
        incomplete[field] = Value::Null;
        let reply = v
            .send(
                "arrivals",
                &v.joining("2026-11-10", json!([incomplete])).await,
            )
            .await;
        assert_error(&reply, &format!("members.0.{field}"), "required");
    }
    let refused = async |member: Value, field: &str, code: &str| {
        let body = v.joining("2026-11-10", json!([member])).await;
        assert_error(&v.send("arrivals", &body).await, field, code);
    };
    refused(person("Tuti", "head"), "members", "head_twice").await;
    for (nik, code) in [
        (WAGIYEM, "nik_taken"),
        (NEWCOMER, "nik_taken"),
        (CARD, "nik_is_card_number"),
    ] {
        let mut member = person("Tuti", "relative");
        member["nik"] = nik.into();
        refused(member, "members.0.nik", code).await;
    }
    let mut member = person("Tuti", "relative");
    member["id"] = v.alone["members"][0]["id"].clone();
    refused(member, "members.0.id", "resident_elsewhere").await;

    let nobody = v.joining("2026-11-10", json!([])).await;
    assert_error(&v.send("arrivals", &nobody).await, "members", "required");
    // The card holds forty, those who went included.
    let many: Vec<Value> = (0..36).map(|_| person("Tuti", "relative")).collect();
    let many = v.joining("2026-11-10", many.into()).await;
    v.record("arrivals", &many).await;
    let full = v
        .joining("2026-11-10", json!([person("Tuti", "relative")]))
        .await;
    assert_error(
        &v.send("arrivals", &full).await,
        "members",
        "too_many_items",
    );

    let mut taken = v.arrival(2, "2026-11-10").await;
    taken["family"]["new"]["card_number"] = CARD.into();
    let reply = v.send("arrivals", &taken).await;
    assert_error(&reply, "card_number", "card_number_taken");
    // Another form made the Family that has this id.
    let mut taken = v.arrival(2, "2026-11-10").await;
    taken["family"]["new"]["id"] = v.alone["id"].clone();
    let reply = v.send("arrivals", &taken).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
}

#[sqlx::test]
async fn someone_who_left_comes_back(pool: PgPool) {
    let v = Village::new(pool).await;
    let wagiyem = &v.couple["members"][1]["id"];
    // Corrected once since the lock.
    v.run(
        "UPDATE residents SET citizenship = 'wna', citizenship_corrected_on = '2026-11-05'
         WHERE name = 'Wagiyem'",
    )
    .await;
    let mut departure = v.departure(&v.couple, "2026-11-10").await;
    departure["residents"] = json!([wagiyem]);
    v.record("departures", &departure).await;

    let mut form = v.arrival(2, "2026-11-20").await;
    form["family"]["new"]["members"][0] = json!({
        "id": Uuid::new_v4(), "nik": WAGIYEM, "name": "Wagiyem Lestari", "sex": "female",
        "relationship": "head", "birth_date": "1983-07-15", "citizenship": "wni",
    });
    let reply = v.h.post(LOOKUP, &v.admin, json!({"nik": WAGIYEM})).await;
    assert_eq!(
        reply.body["matches"][0]["resident"],
        json!({"id": wagiyem, "name": "Wagiyem", "state": "left"})
    );
    let reply = v.send("arrivals", &form).await;
    assert_problem(&reply, StatusCode::CONFLICT, "nik_left");
    assert_eq!(reply.body["about"], json!({"resident_ids": [wagiyem]}));

    // Only someone the form brings back can return.
    form["returning"] = json!([wagiyem, v.alone["members"][0]["id"]]);
    let reply = v.send("arrivals", &form).await;
    assert_error(&reply, "returning", "invalid");
    // Her old Family's form is out of date from now on.
    let old = v.family(&v.couple["id"]).await["updated_at"].clone();
    form["returning"] = json!([wagiyem]);
    let change = v.record("arrivals", &form).await;
    assert_eq!(
        change["people"],
        json!([{
            "id": wagiyem, "name": "Wagiyem Lestari",
            "before": {"family": v.couple["id"], "state": "left", "relationship": "wife"},
            "after": {
                "family": form["family"]["new"]["id"], "state": "active", "relationship": "head",
            },
            "entry_voided": false,
        }])
    );
    assert_ne!(v.family(&v.couple["id"]).await["updated_at"], old);
    let people = v
        .count("SELECT count(*) FROM residents WHERE nik = '9999995507830002'")
        .await;
    assert_eq!(people, 1);
    assert_eq!(
        v.members(&form["family"]["new"]["id"]).await,
        [line("Wagiyem Lestari", "active", "head")]
    );
    // What a void puts back, with the date of the correction before; and when each
    // was corrected now.
    let stored = async |change: &Value| -> (Value, Option<String>, Option<String>) {
        sqlx::query_as(
            "SELECT c.overwritten, r.sex_corrected_on::text, r.citizenship_corrected_on::text
             FROM population_change_residents c JOIN residents r ON r.id = c.resident_id
             WHERE c.change_id = $1::text::uuid",
        )
        .bind(change["id"].as_str())
        .fetch_one(&v.h.pool)
        .await
        .unwrap()
    };
    let today = Some("2026-11-25".to_owned());
    let overwritten = json!({
        "name": "Wagiyem", "citizenship": "wna", "citizenship_corrected_on": "2026-11-05",
    });
    assert_eq!(stored(&change).await, (overwritten, None, today.clone()));

    // She leaves her new Family and joins the old one, where she stands last.
    let leaving = v.departure(&form["family"]["new"], "2026-11-21").await;
    v.record("departures", &leaving).await;
    let mut member = form["family"]["new"]["members"][0].clone();
    for (field, value) in [
        ("sex", "male"),
        ("relationship", "relative"),
        ("citizenship", "wna"),
    ] {
        member[field] = value.into();
    }
    let mut joining = v.joining("2026-11-22", json!([member])).await;
    joining["returning"] = json!([wagiyem]);
    let change = v.record("arrivals", &joining).await;
    assert_eq!(
        v.members(&v.couple["id"]).await,
        [
            line("Sutrisno", "active", "head"),
            line("Budi", "active", "child"),
            line("Wagiyem Lestari", "active", "relative"),
        ]
    );
    // Her sex was never corrected before.
    let overwritten = json!({
        "sex": "female", "sex_corrected_on": null,
        "citizenship": "wni", "citizenship_corrected_on": "2026-11-25",
    });
    assert_eq!(stored(&change).await, (overwritten, today.clone(), today));
}

/// The form of a return may correct a birth date, but nobody left before they
/// were born.
#[sqlx::test]
async fn who_comes_back_was_born_before_they_left(pool: PgPool) {
    let v = Village::new(pool).await;
    let wagiyem = &v.couple["members"][1]["id"];
    let mut departure = v.departure(&v.couple, "2026-11-10").await;
    departure["residents"] = json!([wagiyem]);
    v.record("departures", &departure).await;

    let mut member = person("Wagiyem", "relative");
    member["nik"] = WAGIYEM.into();
    member["birth_date"] = "2026-11-11".into();
    let mut form = v.joining("2026-11-20", json!([member])).await;
    form["returning"] = json!([wagiyem]);
    let reply = v.send("arrivals", &form).await;
    assert_error(&reply, "members.0.birth_date", "invalid");
    // The day itself is in time.
    form["family"]["join"]["members"][0]["birth_date"] = "2026-11-10".into();
    v.record("arrivals", &form).await;
}

#[sqlx::test]
async fn an_emptied_family_is_used_again(pool: PgPool) {
    let v = Village::new(pool).await;
    let all = v.departure(&v.couple, "2026-11-10").await;
    v.record("departures", &all).await;
    let mut form = v.arrival(1, "2026-11-20").await;
    let new = &mut form["family"]["new"];
    new["rt_id"] = json!(v.h.rt(2, 1).await);
    new["card_number"] = CARD.into();
    new["address"] = "Jl. Kenanga 2".into();
    new["members"][0]["nik"] = WAGIYEM.into();
    form["returning"] = json!([v.couple["members"][1]["id"]]);
    // A NIK may not be the number of the card it stands on, new or not.
    let mut wrong = form.clone();
    wrong["family"]["new"]["members"][0]["nik"] = CARD.into();
    let reply = v.send("arrivals", &wrong).await;
    assert_error(&reply, "members.0.nik", "nik_is_card_number");

    let change = v.record("arrivals", &form).await;
    let family = &change["families"][0];
    assert_eq!(family["family"]["id"], v.couple["id"]);
    assert_eq!(family["created"], false);
    assert_eq!(family["place_before"], v.couple["place"]);
    assert_eq!(family["place_after"], v.alone["place"]);
    assert_eq!(v.count("SELECT count(*) FROM families").await, 2);
    let now = v.family(&v.couple["id"]).await;
    assert_eq!(now["place"], v.alone["place"]);
    assert_eq!(now["address"], "Jl. Kenanga 2");
    let before: String =
        sqlx::query_scalar("SELECT address_before FROM population_change_families")
            .fetch_one(&v.h.pool)
            .await
            .unwrap();
    assert_eq!(before, "Jl. Melati 7");
    assert_eq!(
        v.members(&v.couple["id"]).await,
        [
            line("Sutrisno", "left", "head"),
            line("Budi", "left", "child"),
            line("Tini", "active", "head"),
        ]
    );
}

#[sqlx::test]
async fn the_dead_do_not_arrive(pool: PgPool) {
    let v = Village::new(pool).await;
    let death = v.death(&v.couple, 1, "2026-11-10").await;
    let death = v.record("deaths", &death).await;
    let mut form = v.arrival(2, "2026-11-20").await;
    form["family"]["new"]["members"][0]["nik"] = WAGIYEM.into();
    let wagiyem = &v.couple["members"][1]["id"];
    for returning in [json!([]), json!([wagiyem])] {
        form["returning"] = returning;
        let reply = v.send("arrivals", &form).await;
        assert_problem(&reply, StatusCode::CONFLICT, "nik_of_dead");
        assert_eq!(
            reply.body["about"],
            json!({
                "change_id": death["id"], "date": "2026-11-10", "resident_ids": [wagiyem],
            })
        );
    }
    let reply = v.h.post(LOOKUP, &v.admin, json!({"nik": WAGIYEM})).await;
    assert_eq!(reply.body["matches"][0]["resident"]["state"], "died");
}

#[sqlx::test]
async fn dates_have_an_order(pool: PgPool) {
    let mut v = Village::new(pool).await;
    // Everyone here is from the Baseline, so a date before it is no mistake.
    let birth = v.birth("2026-10-03").await;
    v.record("births", &birth).await;

    // 30 November, 23:30 in the Village: tomorrow is another month.
    v.later(datetime!(2026-11-30 16:30 UTC)).await;
    let death = v.death(&v.alone, 0, "2026-12-01").await;
    let reply = v.send("deaths", &death).await;
    assert_problem(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "event_date_future",
    );
    // 00:30.
    v.later(datetime!(2026-11-30 17:30 UTC)).await;
    let arrived = v
        .record("arrivals", &v.arrival(2, "2026-12-01").await)
        .await;
    let tini = v.family(&arrived["families"][0]["family"]["id"]).await;

    // Before the last change of someone's place, by one day and by a month.
    let kartini = v.departure(&v.alone, "2026-11-30").await;
    let left = v.record("departures", &kartini).await;
    let mut back = v.arrival(3, "2026-11-29").await;
    v.run("UPDATE residents SET nik = '9999991708900003' WHERE name = 'Kartini'")
        .await;
    back["family"]["new"]["members"][0]["nik"] = NEWCOMER.into();
    back["returning"] = json!([v.alone["members"][0]["id"]]);
    assert_too_early(&v.send("arrivals", &back).await, &left);
    let early = v.death(&tini, 0, "2026-11-30").await;
    assert_too_early(&v.send("deaths", &early).await, &arrived);
    // Before the Family came into being.
    let mut birth = v.birth("2026-11-30").await;
    birth["family"] = tini["id"].clone();
    birth["updated_at"] = tini["updated_at"].clone();
    assert_too_early(&v.send("births", &birth).await, &arrived);
    // On the same day it is in time.
    birth["header"] = header("2026-12-01");
    v.record("births", &birth).await;
    back["header"] = header("2026-11-30");
    v.record("arrivals", &back).await;

    // A change of the relationship only is no change of anyone's place.
    let budi = &v.couple["members"][2]["id"];
    let mut gone = v.departure(&v.couple, "2026-12-01").await;
    let now = v.family(&v.couple["id"]).await;
    gone["residents"] = json!([v.couple["members"][0]["id"], now["members"][3]["id"]]);
    gone["new_head"] = json!({
        "family": now["id"], "updated_at": now["updated_at"],
        "head": v.couple["members"][1]["id"],
        "relationships": [{"resident": budi, "relationship": "other"}],
    });
    v.record("departures", &gone).await;
    let death = v.death(&v.couple, 2, "2026-11-15").await;
    v.record("deaths", &death).await;
    // The birth of October is late, and 30 November and 1 December are apart.
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 1, 1, 1, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 1, 0]),
            row("2026-12 Mawar", [4, 1, 1, 0, 2, 4]),
        ]
    );
}

#[sqlx::test]
async fn nothing_happens_to_someone_before_they_were_born(pool: PgPool) {
    let v = Village::new(pool).await;
    let mut baby = person("Tono", "child");
    baby["birth_date"] = "2026-11-10".into();
    let mut founding = v.arrival(2, "2026-11-09").await;
    let members = founding["family"]["new"]["members"].as_array_mut();
    members.unwrap().push(baby.clone());
    let reply = v.send("arrivals", &founding).await;
    assert_error(&reply, "members.1.birth_date", "invalid");
    let joining = v.joining("2026-11-09", json!([baby])).await;
    let reply = v.send("arrivals", &joining).await;
    assert_error(&reply, "members.0.birth_date", "invalid");
    v.run("UPDATE residents SET birth_date = '2026-11-10' WHERE name = 'Budi'")
        .await;
    let death = v.death(&v.couple, 2, "2026-11-09").await;
    let reply = v.send("deaths", &death).await;
    assert_error(&reply, "header.happened_on", "invalid");
    // Budi is the last of the three who would leave.
    let departure = v.departure(&v.couple, "2026-11-09").await;
    let reply = v.send("departures", &departure).await;
    assert_error(&reply, "header.happened_on", "invalid");

    // On the day itself all of it can be.
    founding["header"] = header("2026-11-10");
    v.record("arrivals", &founding).await;
    let mut departure = v.departure(&v.couple, "2026-11-10").await;
    departure["residents"] = json!([v.couple["members"][2]["id"]]);
    v.record("departures", &departure).await;
    v.run("UPDATE residents SET birth_date = '2026-11-10' WHERE name = 'Wagiyem'")
        .await;
    let death = v.death(&v.couple, 1, "2026-11-10").await;
    v.record("deaths", &death).await;
}

/// An arrival that brings an emptied Family to another RT: `recap` cannot tell
/// that its date is too early, and would count someone else as moved.
#[sqlx::test]
async fn an_emptied_family_moves_after_it_was_emptied(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let mut some = v.departure(&v.couple, "2026-11-20").await;
    some["residents"] = json!([v.couple["members"][2]["id"]]);
    v.record("departures", &some).await;
    let emptied = v.departure(&v.couple, "2026-12-10").await;
    let emptied = v.record("departures", &emptied).await;

    // Tini, whom no change concerns yet, uses the Family at `rt` in Melati or
    // Mawar.
    let used_again = async |rt: Uuid, on: &str| {
        let mut form = v.arrival(1, on).await;
        form["family"]["new"]["card_number"] = CARD.into();
        form["family"]["new"]["rt_id"] = json!(rt);
        form
    };
    let melati = v.h.rt(2, 1).await;
    let form = used_again(melati, "2026-12-09").await;
    assert_too_early(&v.send("arrivals", &form).await, &emptied);
    let form = used_again(melati, "2026-12-10").await;
    let moved = v.record("arrivals", &form).await;

    // Before it moved.
    let tini = v.departure(&v.couple, "2026-12-10").await;
    v.record("departures", &tini).await;
    let form = used_again(v.h.rt(1, 1).await, "2026-12-09").await;
    let reply = v.send("arrivals", &form).await;
    assert_problem(
        &reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "event_date_too_early",
    );
    // The move alone is enough, also without anyone taken out after it.
    v.run(
        "UPDATE population_changes SET happened_on = '2026-12-01' WHERE kind = 'departure'
             AND happened_on = '2026-12-10'",
    )
    .await;
    assert_too_early(&v.send("arrivals", &form).await, &moved);

    // Where it is now, it is not moved again. Before it came there, an Arrival
    // would still count where it was then.
    let form = used_again(melati, "2026-12-09").await;
    assert_too_early(&v.send("arrivals", &form).await, &moved);
    let form = used_again(melati, "2026-12-10").await;
    let again = v.record("arrivals", &form).await;
    assert_eq!(again["families"][0]["created"], false);
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 1, 2]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [2, 0, 0, 0, 2, 0]),
            row("2026-12 Melati", [1, 0, 2, 0, 1, 2]),
            row("2027-01 Melati", [2, 0, 0, 0, 0, 2]),
        ]
    );
}

/// A Family that never moved is used again where it always was: also before the
/// last one left it, the recap counts everyone in the right Hamlet.
#[sqlx::test]
async fn an_emptied_family_that_stays_is_used_at_any_date(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let all = v.departure(&v.couple, "2026-12-10").await;
    v.record("departures", &all).await;
    let mut form = v.arrival(3, "2026-11-05").await;
    form["family"]["new"]["card_number"] = CARD.into();
    let again = v.record("arrivals", &form).await;
    assert_eq!(again["families"][0]["family"]["id"], v.couple["id"]);
    assert_eq!(again["families"][0]["place_after"], Value::Null);
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [4, 0, 0, 0, 3, 1]),
            row("2026-12 Melati", [1, 0, 0, 0, 0, 1]),
            row("2027-01 Mawar", [1, 0, 0, 0, 0, 1]),
            row("2027-01 Melati", [1, 0, 0, 0, 0, 1]),
        ]
    );
}

/// An Arrival used an emptied Family again in another Hamlet. Who enters it with
/// an earlier date would count where the Family of others once was.
#[sqlx::test]
async fn nobody_enters_a_family_before_it_was_used_again_elsewhere(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let all = v.departure(&v.couple, "2026-11-10").await;
    v.record("departures", &all).await;
    let mut form = v.arrival(1, "2026-12-20").await;
    form["family"]["new"]["card_number"] = CARD.into();
    form["family"]["new"]["rt_id"] = json!(v.h.rt(2, 1).await);
    let moved = v.record("arrivals", &form).await;

    let entering = async |on: &str| {
        let members = json!([person("Tuti", "relative")]);
        [
            ("births", v.birth(on).await),
            ("arrivals", v.joining(on, members).await),
        ]
    };
    for on in ["2026-11-28", "2026-12-19"] {
        for (kind, body) in entering(on).await {
            assert_too_early(&v.send(kind, &body).await, &moved);
        }
    }
    let [(_, birth), _] = entering("2026-12-20").await;
    v.record("births", &birth).await;
    let [_, (_, joining)] = entering("2026-12-20").await;
    v.record("arrivals", &joining).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 3, 0]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Melati", [1, 1, 2, 0, 0, 4]),
            row("2027-01 Melati", [4, 0, 0, 0, 0, 4]),
        ]
    );
}

/// The Family came into being with the change that made it, wherever it went
/// since.
#[sqlx::test]
async fn a_family_is_not_used_before_it_came_into_being(pool: PgPool) {
    let v = Village::new(pool).await;
    let mut founding = v.arrival(2, "2026-11-20").await;
    founding["family"]["new"]["card_number"] = "9999990101200002".into();
    let founded = v.record("arrivals", &founding).await;
    let leaving = v.departure(&founding["family"]["new"], "2026-11-20").await;
    v.record("departures", &leaving).await;
    let mut form = v.arrival(2, "2026-11-19").await;
    form["family"]["new"]["card_number"] = "9999990101200002".into();
    assert_too_early(&v.send("arrivals", &form).await, &founded);
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 1, 3]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
        ]
    );
}

#[sqlx::test]
async fn nothing_happens_before_the_lock(pool: PgPool) {
    let v = Village::new(pool).await;
    let bodies = [
        ("births", v.birth("2026-11-20").await),
        ("deaths", v.death(&v.alone, 0, "2026-11-20").await),
        ("arrivals", v.arrival(2, "2026-11-20").await),
        ("departures", v.departure(&v.alone, "2026-11-20").await),
    ];
    let reply =
        v.h.post(&format!("{BASELINE}/undo"), &v.admin, json!({}))
            .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    for (kind, body) in bodies {
        let reply = v.send(kind, &body).await;
        assert_problem(&reply, StatusCode::CONFLICT, "population_not_locked");
    }
}

#[sqlx::test]
async fn an_rt_that_is_inactive_takes_nobody_in(pool: PgPool) {
    let v = Village::new(pool).await;
    v.run("UPDATE region_units SET is_active = false WHERE level = 'rt'")
        .await;
    for (kind, body) in [
        ("births", v.birth("2026-11-20").await),
        ("arrivals", v.arrival(2, "2026-11-20").await),
        (
            "arrivals",
            v.joining("2026-11-20", json!([person("Tuti", "relative")]))
                .await,
        ),
    ] {
        assert_error(&v.send(kind, &body).await, "rt_id", "rt_inactive");
    }
    // Leaving one is no problem.
    let departure = v.departure(&v.couple, "2026-11-20").await;
    v.record("departures", &departure).await;
}

#[sqlx::test]
async fn the_first_event_ends_the_undo(pool: PgPool) {
    let v = Village::new(pool).await;
    // A refusal is no event.
    let future = v.birth("2026-11-26").await;
    v.send("births", &future).await;
    assert_eq!(v.h.get(STATUS, &v.admin).await.body["can_undo"], true);
    let birth = v.birth("2026-11-20").await;
    v.record("births", &birth).await;
    assert_eq!(v.h.get(STATUS, &v.admin).await.body["can_undo"], false);
}

#[sqlx::test]
async fn an_event_leaves_a_trace_without_a_name(pool: PgPool) {
    let v = Village::new(pool).await;
    let logs = common::capture_logs();
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| {
        let id = v.couple["members"][n]["id"].as_str().unwrap();
        id.parse::<Uuid>().unwrap()
    });
    let kartini: Uuid = v.alone["members"][0]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    v.run("DELETE FROM audit_entries").await;
    let mut death = v.death(&v.couple, 0, "2026-11-20").await;
    death["new_head"] = json!({
        "family": v.couple["id"], "updated_at": v.couple["updated_at"], "head": wagiyem,
        "relationships": [{"resident": budi, "relationship": "child"}],
    });
    let death = v.record("deaths", &death).await;
    let birth = v.birth("2026-11-20").await;
    let birth = v.record("births", &birth).await;
    let departure = v.departure(&v.alone, "2026-11-20").await;
    let departure = v.record("departures", &departure).await;
    let arrival = v.arrival(2, "2026-11-20").await;
    let arrival = v.record("arrivals", &arrival).await;

    let entries: Vec<(String, String, String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT action, object_type, object_id, summary, changes, resident_ids
         FROM audit_entries ORDER BY id",
    )
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let recorded = |change: &Value, summary: &str, resident: Uuid| {
        let [action, object, summary] = ["create", "population_change", summary].map(str::to_owned);
        let id = change["id"].as_str().unwrap().to_owned();
        (action, object, id, summary, json!([]), vec![resident])
    };
    let of = |change: &Value| change["people"][0]["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        entries,
        [
            recorded(&death, "Recorded a death", sutrisno),
            (
                "update".to_owned(),
                "resident".to_owned(),
                wagiyem.to_string(),
                "Updated resident".to_owned(),
                json!([{
                    "field": "relationship", "before": "wife", "after": "head",
                    "sensitive": true,
                }]),
                vec![wagiyem],
            ),
            recorded(&birth, "Recorded a birth", of(&birth)),
            recorded(&departure, "Recorded a departure", kartini),
            recorded(&arrival, "Recorded an arrival", of(&arrival)),
        ]
    );
    let output = logs.text();
    for name in ["Sutrisno", "Kartini", SUTRISNO] {
        assert!(!output.contains(name), "{name}");
    }
}

/// D-92, and the migration's own rights.
#[sqlx::test]
async fn an_event_is_never_deleted(pool: PgPool) {
    let v = Village::new(pool.clone()).await;
    let birth = v.birth("2026-11-20").await;
    v.record("births", &birth).await;
    for table in [
        "population_change_residents",
        "population_change_families",
        "population_changes",
    ] {
        for verb in ["DELETE FROM", "TRUNCATE"] {
            let mut tx = pool.begin().await.unwrap();
            sqlx::query("SET LOCAL ROLE pranata_app")
                .execute(&mut *tx)
                .await
                .unwrap();
            let statement = format!("{verb} {table}");
            let error = sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
                .execute(&mut *tx)
                .await
                .unwrap_err();
            let code = error
                .as_database_error()
                .and_then(sqlx::error::DatabaseError::code);
            assert_eq!(code.as_deref(), Some("42501"), "{statement}");
        }
    }
}

#[sqlx::test]
async fn changes_are_found_again(pool: PgPool) {
    let v = Village::new(pool).await;
    let birth = v.record("births", &v.birth("2026-11-20").await).await;
    let death = v
        .record("deaths", &v.death(&v.alone, 0, "2026-10-31").await)
        .await;
    let mut some = v.departure(&v.couple, "2026-11-22").await;
    some["residents"] = json!([v.couple["members"][2]["id"]]);
    let departure = v.record("departures", &some).await;
    let mut again = v.arrival(2, "2026-11-23").await;
    v.run("UPDATE residents SET nik = '9999991708900003' WHERE name = 'Budi'")
        .await;
    again["family"]["new"]["members"][0]["nik"] = NEWCOMER.into();
    again["returning"] = some["residents"].clone();
    let arrival = v.record("arrivals", &again).await;

    let reader =
        v.h.session(&[pranata::access::Permission::ResidentRead])
            .await;
    let find = async |body: Value| {
        let reply = v.h.post(&format!("{CHANGES}/search"), &reader, body).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.headers["cache-control"], "no-store");
        reply.body
    };
    // Newest first by date.
    let all = find(json!({"filter": {}})).await;
    let as_now = async |change: &Value| {
        let path = format!("{CHANGES}/{}", change["id"].as_str().unwrap());
        let reply = v.h.get(&path, &reader).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    };
    let [birth, death, departure, arrival] = [
        as_now(&birth).await,
        as_now(&death).await,
        as_now(&departure).await,
        as_now(&arrival).await,
    ];
    assert_eq!(
        all,
        json!({"total": 4, "changes": [arrival, departure, birth, death]})
    );
    // Budi came back under another name.
    assert_eq!(departure["people"][0]["name"], "Tini");
    for (filter, expected) in [
        (json!({"kind": "death"}), vec![&death]),
        (json!({"month": "2026-10-01"}), vec![&death]),
        (
            json!({"month": "2026-11-01"}),
            vec![&arrival, &departure, &birth],
        ),
        (
            json!({"resident_id": some["residents"][0]}),
            vec![&arrival, &departure],
        ),
        // Also where someone came from.
        (
            json!({"family_id": v.couple["id"]}),
            vec![&arrival, &departure, &birth],
        ),
        (
            json!({"family_id": v.couple["id"], "kind": "birth"}),
            vec![&birth],
        ),
        (json!({"month": "2026-12-01"}), vec![]),
    ] {
        let found = find(json!({"filter": filter})).await;
        assert_eq!(found["changes"], json!(expected), "{filter}");
        assert_eq!(found["total"], expected.len(), "{filter}");
    }
    let second = find(json!({"filter": {}, "page": 2})).await;
    assert_eq!(second, json!({"total": 4, "changes": []}));
    for (body, field) in [
        (json!({"filter": {"month": "2026-11-02"}}), "month"),
        (json!({"filter": {}, "page": 0}), "page"),
    ] {
        let reply = v.h.post(&format!("{CHANGES}/search"), &reader, body).await;
        assert_error(&reply, field, "invalid");
    }
    for unknown in [Uuid::new_v4().to_string(), "x".to_owned()] {
        let reply = v.h.get(&format!("{CHANGES}/{unknown}"), &reader).await;
        assert_problem(&reply, StatusCode::NOT_FOUND, "change_not_found");
    }
}
