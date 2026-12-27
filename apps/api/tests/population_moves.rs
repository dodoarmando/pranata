//! Internal Moves, splits and joins after the lock (D-69, D-72, D-73, D-81).

mod common;
mod population_harness;

use axum::http::StatusCode;
use population_harness::{
    BASELINE, CARD, Reply, SUTRISNO, assert_problem,
    locked::{
        Village, assert_error, assert_too_early, header, line, newborn, person, repeats, row,
    },
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::{date, datetime};
use uuid::Uuid;

/// The card of a Family that a test founds.
const NEW_CARD: &str = "9999990101200002";

/// A Family as the form last read it: now.
async fn as_read(v: &Village, family: &Value) -> Value {
    let now = v.family(family).await;
    json!({"family": now["id"], "updated_at": now["updated_at"]})
}

/// Families go to an RT together.
async fn moving(v: &Village, families: &[&Value], rt: Uuid, on: &str) -> Value {
    let mut read = Vec::new();
    for family in families {
        read.push(as_read(v, family).await);
    }
    json!({"header": header(on), "families": read, "rt_id": rt})
}

/// `movers`, each with their new relationship, leave the Families `from` for a
/// new one at `rt`.
async fn founding(
    v: &Village,
    from: &[&Value],
    movers: &[(&Value, &str)],
    rt: Uuid,
    on: &str,
) -> Value {
    let target = json!({"new": {"id": Uuid::new_v4(), "rt_id": rt}});
    regroup(v, target, from, movers, on).await
}

/// As [`founding`], into the Family `to`.
async fn into_family(
    v: &Village,
    to: &Value,
    from: &[&Value],
    movers: &[(&Value, &str)],
    on: &str,
) -> Value {
    let target = json!({"existing": as_read(v, to).await});
    regroup(v, target, from, movers, on).await
}

async fn regroup(
    v: &Village,
    target: Value,
    from: &[&Value],
    movers: &[(&Value, &str)],
    on: &str,
) -> Value {
    let mut sources = Vec::new();
    for family in from {
        sources.push(as_read(v, family).await);
    }
    let movers: Vec<Value> = movers
        .iter()
        .map(|(resident, relationship)| json!({"resident": resident, "relationship": relationship}))
        .collect();
    json!({"header": header(on), "target": target, "movers": movers, "sources": sources})
}

/// Who heads `family` from now on, and what the others who stay are to them.
async fn heads(v: &Village, family: &Value, head: &Value, others: Value) -> Value {
    let mut new_head = as_read(v, family).await;
    new_head["head"] = head.clone();
    new_head["relationships"] = others;
    new_head
}

/// The refusal names these Families and nothing else.
#[track_caller]
fn assert_about_families(reply: &Reply, status: StatusCode, code: &str, families: &[&Value]) {
    assert_problem(reply, status, code);
    assert_eq!(reply.body["about"], json!({"family_ids": families}));
}

/// Tini founds a Family at RT 2 of Mawar.
async fn tini(v: &Village, on: &str) -> (Value, Value) {
    let arrived = v.record("arrivals", &v.arrival(2, on).await).await;
    (arrived["families"][0]["family"]["id"].clone(), arrived)
}

#[sqlx::test]
async fn families_move_together_or_not_at_all(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, melati) = (&v.couple["id"], v.h.rt(2, 1).await);
    let (tini, _) = tini(&v, "2026-11-10").await;
    let mut form = moving(&v, &[couple, &tini], melati, "2026-11-20").await;
    // Someone changed Tini's Family meanwhile.
    let read = form["families"][1]["updated_at"].clone();
    form["families"][1]["updated_at"] = "2026-11-01T00:00:00Z".into();
    let before = [v.family(couple).await, v.family(&tini).await];
    let reply = v.send("moves", &form).await;
    assert_about_families(&reply, StatusCode::CONFLICT, "stale_write", &[&tini]);
    assert_eq!([v.family(couple).await, v.family(&tini).await], before);
    assert_eq!(
        v.count("SELECT count(*) FROM population_changes WHERE kind = 'move'")
            .await,
        0
    );

    form["families"][1]["updated_at"] = read;
    let change = v.record("moves", &form).await;
    assert_eq!(change["kind"], "move");
    assert_eq!(change["place"], Value::Null);
    for family in change["families"].as_array().unwrap() {
        assert_eq!(family["created"], false);
        assert_eq!(family["place_before"]["hamlet"], "Mawar");
        assert_eq!(family["place_after"]["hamlet"], "Melati");
    }
    assert_eq!(change["families"].as_array().unwrap().len(), 2);
    // Everyone in them is told, and stands where they stood.
    let people = change["people"].as_array().unwrap();
    assert_eq!(people.len(), 4);
    for person in people {
        assert_eq!(person["before"], person["after"], "{person}");
    }
    let now = v.family(couple).await;
    assert_eq!(now["place"], v.alone["place"]);
    assert_eq!(now["address"], "Jl. Melati 7");
    assert_eq!(now["members"], before[0]["members"]);
    assert_ne!(now["updated_at"], before[0]["updated_at"]);
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 4, 0]),
            row("2026-11 Melati", [1, 0, 4, 0, 0, 5]),
        ]
    );
}

#[sqlx::test]
async fn one_family_moves_with_its_address(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let mut form = moving(&v, &[couple], v.h.rt(1, 1).await, "2026-11-20").await;
    form["address"] = " Jl. Kenanga 2 ".into();
    v.record("moves", &form).await;
    assert_eq!(v.family(couple).await["address"], "Jl. Kenanga 2");
    // What a void puts back.
    let stored: (bool, bool, Option<String>, bool) = sqlx::query_as(
        "SELECT rt_before::text = $1, rt_after::text = $2, address_before, created
         FROM population_change_families",
    )
    .bind(v.couple["place"]["rt_id"].as_str())
    .bind(form["rt_id"].as_str())
    .fetch_one(&v.h.pool)
    .await
    .unwrap();
    assert_eq!(stored, (true, true, Some("Jl. Melati 7".to_owned()), false));
    // Inside one Hamlet no column shows it.
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 0, 3]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
        ]
    );
    // Without an address the one that is recorded stays.
    let form = moving(&v, &[couple], v.h.rt(1, 2).await, "2026-11-20").await;
    v.record("moves", &form).await;
    assert_eq!(v.family(couple).await["address"], "Jl. Kenanga 2");
}

/// A void puts an address back only while it is still what the change wrote, so
/// each change says whether it wrote one, and which.
#[sqlx::test]
async fn a_change_keeps_the_address_it_wrote(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let mut form = moving(&v, &[couple], v.h.rt(1, 1).await, "2026-11-10").await;
    form["address"] = "Jl. Kenanga 2".into();
    v.record("moves", &form).await;
    let form = moving(&v, &[couple], v.h.rt(1, 2).await, "2026-11-10").await;
    v.record("moves", &form).await;
    let budi = [(&v.couple["members"][2]["id"], "head")];
    let form = founding(&v, &[couple], &budi, v.h.rt(1, 1).await, "2026-11-10").await;
    v.record("regroups", &form).await;
    // Used again where it is, and then by a form that knows no address.
    let all = v.departure(&v.couple, "2026-11-10").await;
    v.record("departures", &all).await;
    let head = json!([person("Tini", "head")]);
    v.record("arrivals", &v.joining("2026-11-10", head).await)
        .await;
    let all = v.departure(&v.couple, "2026-11-10").await;
    v.record("departures", &all).await;
    let mut form = v.arrival(2, "2026-11-10").await;
    form["family"]["new"]["card_number"] = CARD.into();
    v.record("arrivals", &form).await;
    assert_eq!(v.family(couple).await["address"], Value::Null);

    let stored: Vec<(String, Option<String>, bool, Option<String>)> = sqlx::query_as(
        "SELECT c.kind, f.address_before, f.address_written, f.address_after
         FROM population_changes c JOIN population_change_families f ON f.change_id = c.id
         ORDER BY c.seq",
    )
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let wrote = |kind: &str, before: Option<&str>, written: bool, after: Option<&str>| {
        let [before, after] = [before, after].map(|address| address.map(str::to_owned));
        (kind.to_owned(), before, written, after)
    };
    let kenanga = Some("Jl. Kenanga 2");
    assert_eq!(
        stored,
        [
            wrote("move", Some("Jl. Melati 7"), true, kenanga),
            wrote("move", kenanga, false, None),
            wrote("regroup", None, true, None),
            wrote("arrival", kenanga, false, None),
            wrote("arrival", kenanga, true, None),
        ]
    );
}

#[sqlx::test]
async fn a_move_that_cannot_be(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let (mawar, melati) = (v.h.rt(1, 1).await, v.h.rt(2, 1).await);
    let both = moving(&v, &[couple, alone], melati, "2026-11-20").await;
    let reply = v.send("moves", &both).await;
    let refused = StatusCode::UNPROCESSABLE_ENTITY;
    assert_about_families(&reply, refused, "same_rt", &[alone]);

    let changed = async |edit: &dyn Fn(&mut Value)| {
        let mut form = moving(&v, &[couple, alone], mawar, "2026-11-20").await;
        edit(&mut form);
        v.send("moves", &form).await
    };
    let one = as_read(&v, couple).await;
    for (families, code) in [
        (json!([]), "required"),
        (json!([one, one]), "invalid"),
        (json!(vec![&one; 101]), "too_many_items"),
    ] {
        let reply = changed(&|form| form["families"] = families.clone()).await;
        assert_error(&reply, "families", code);
    }
    // Two Families share no address.
    let reply = changed(&|form| form["address"] = "Jl. Kenanga 2".into()).await;
    assert_error(&reply, "address", "invalid");
    let reply = changed(&|form| {
        form["families"] = json!([one]);
        form["address"] = format!("Rumah {CARD}").into();
    })
    .await;
    assert_error(&reply, "address", "number_in_text");
    let reply = changed(&|form| form["rt_id"] = v.couple["place"]["hamlet_id"].clone()).await;
    assert_error(&reply, "rt_id", "rt_unknown");
    let reply = changed(&|form| form["families"][0]["family"] = json!(Uuid::new_v4())).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "family_not_found");
    let reply = changed(&|form| form["header"] = header("2026-11-26")).await;
    assert_problem(&reply, refused, "event_date_future");

    v.run("UPDATE region_units SET is_active = false WHERE level = 'rt' AND number = 1")
        .await;
    let reply = changed(&|_| {}).await;
    assert_error(&reply, "rt_id", "rt_inactive");
    v.run("UPDATE region_units SET is_active = true").await;
    // Nobody lives in it, so nobody moves.
    v.record("departures", &v.departure(&v.alone, "2026-11-20").await)
        .await;
    let reply = changed(&|_| {}).await;
    assert_error(&reply, "families", "invalid");
}

#[sqlx::test]
async fn moves_have_an_order(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let couple = &v.couple["id"];
    let (mawar, melati) = (v.h.rt(1, 1).await, v.h.rt(2, 1).await);
    let form = moving(&v, &[couple], melati, "2026-12-10").await;
    let moved = v.record("moves", &form).await;
    // Before its last move, by a day and by a month, and inside the Hamlet too.
    for (rt, on) in [
        (mawar, "2026-12-09"),
        (mawar, "2026-11-05"),
        (
            v.couple["place"]["rt_id"]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
            "2026-12-09",
        ),
    ] {
        let form = moving(&v, &[couple], rt, on).await;
        assert_too_early(&v.send("moves", &form).await, &moved);
    }
    // On the day itself it is in time.
    let form = moving(&v, &[couple], mawar, "2026-12-10").await;
    v.record("moves", &form).await;

    // Before it came into being.
    let (tini, arrived) = tini(&v, "2026-12-15").await;
    let form = moving(&v, &[&tini], melati, "2026-12-14").await;
    assert_too_early(&v.send("moves", &form).await, &arrived);
    // Of several Families the latest date counts.
    let form = moving(&v, &[couple, &tini], melati, "2026-12-09").await;
    assert_too_early(&v.send("moves", &form).await, &arrived);
    let form = moving(&v, &[&tini], melati, "2026-12-15").await;
    v.record("moves", &form).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 0, 3]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [3, 0, 4, 0, 4, 3]),
            row("2026-12 Melati", [1, 0, 4, 0, 3, 2]),
            row("2027-01 Mawar", [3, 0, 0, 0, 0, 3]),
            row("2027-01 Melati", [2, 0, 0, 0, 0, 2]),
        ]
    );
}

/// The dates of those who come and go do not bind a move: the recap has everyone
/// where the Family was on their date.
#[sqlx::test]
async fn a_move_takes_along_who_was_there_then(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let couple = &v.couple["id"];
    let budi = json!([v.couple["members"][2]["id"]]);
    // Tuti arrives in December, Budi left in November.
    let members = json!([person("Tuti", "relative")]);
    v.record("arrivals", &v.joining("2026-12-20", members).await)
        .await;
    let mut departure = v.departure(&v.couple, "2026-11-10").await;
    departure["residents"] = budi;
    v.record("departures", &departure).await;
    // The move is typed last and lies between the two.
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2026-12-01").await;
    v.record("moves", &form).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 1, 2]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            // Tuti's arrival was typed before the move, so in this month she
            // arrives in Mawar and moves along.
            row("2026-12 Mawar", [2, 0, 1, 0, 3, 0]),
            row("2026-12 Melati", [1, 0, 3, 0, 0, 4]),
            row("2027-01 Melati", [4, 0, 0, 0, 0, 4]),
        ]
    );
}

/// The move is in an earlier month than who came and than who went.
#[sqlx::test]
async fn a_move_before_who_came_and_who_went(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let couple = &v.couple["id"];
    let members = json!([person("Tuti", "relative")]);
    v.record("arrivals", &v.joining("2026-12-20", members).await)
        .await;
    let mut departure = v.departure(&v.couple, "2027-01-05").await;
    departure["residents"] = json!([v.couple["members"][2]["id"]]);
    v.record("departures", &departure).await;
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2026-11-10").await;
    v.record("moves", &form).await;
    // Typed after the move, and in its month.
    let mut birth = v.birth("2026-11-05").await;
    birth["child"] = newborn("Sari");
    v.record("births", &birth).await;
    // And one who was born when it had moved.
    v.record("births", &v.birth("2026-12-24").await).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 3, 0]),
            row("2026-11 Melati", [1, 1, 3, 0, 0, 5]),
            row("2026-12 Melati", [5, 1, 1, 0, 0, 7]),
            row("2027-01 Melati", [7, 0, 0, 0, 1, 6]),
        ]
    );
}

#[sqlx::test]
async fn a_marriage_founds_a_family(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let (budi, kartini) = (&v.couple["members"][2]["id"], &v.alone["members"][0]["id"]);
    let movers = [(budi, "head"), (kartini, "wife")];
    let mut form = founding(
        &v,
        &[couple, alone],
        &movers,
        v.h.rt(1, 1).await,
        "2026-11-20",
    )
    .await;
    form["target"]["new"]["card_number"] = NEW_CARD.into();
    form["target"]["new"]["address"] = "Jl. Kenanga 2".into();
    let tokens = [v.family(couple).await, v.family(alone).await];
    let change = v.record("regroups", &form).await;
    let id = &form["target"]["new"]["id"];
    assert_eq!(change["kind"], "regroup");
    for (family, created) in [(couple, false), (alone, false), (id, true)] {
        let families = change["families"].as_array().unwrap();
        let told = families.iter().find(|one| one["family"]["id"] == *family);
        assert_eq!(told.unwrap()["created"], created, "{change}");
    }
    let founded = v.family(id).await;
    assert_eq!(founded["address"], "Jl. Kenanga 2");
    assert_eq!(founded["place"]["rt"], 1);
    assert!(founded["card_number_masked"].is_string());
    assert_eq!(
        v.members(id).await,
        [
            line("Budi", "active", "head"),
            line("Kartini", "active", "wife")
        ]
    );
    assert_eq!(
        v.members(couple).await,
        [
            line("Sutrisno", "active", "head"),
            line("Wagiyem", "active", "wife"),
        ]
    );
    // Hers stays, with nobody in it.
    assert_eq!(v.members(alone).await, []);
    for token in tokens {
        assert_ne!(
            v.family(&token["id"]).await["updated_at"],
            token["updated_at"]
        );
    }
    // What a void puts back.
    let stored: Vec<(String, bool, String, String, i16)> = sqlx::query_as(
        "SELECT r.name, c.family_after::text = $1, c.relationship_before, c.relationship_after,
                c.position_before
         FROM population_change_residents c JOIN residents r ON r.id = c.resident_id
         ORDER BY r.name",
    )
    .bind(id.as_str())
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let stood = |name: &str, was: &str, is: &str, position: i16| {
        let [name, was, is] = [name, was, is].map(str::to_owned);
        (name, true, was, is, position)
    };
    assert_eq!(
        stored,
        [
            stood("Budi", "child", "head", 3),
            stood("Kartini", "head", "wife", 1),
        ]
    );
    // She goes from Melati to Mawar; he stays in his Hamlet.
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 1, 0]),
        ]
    );
}

#[sqlx::test]
async fn a_split_whose_head_goes(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let rt = v.h.rt(2, 1).await;
    let form = founding(&v, &[couple], &[(sutrisno, "head")], rt, "2026-11-20").await;
    let reply = v.send("regroups", &form).await;
    let refused = StatusCode::UNPROCESSABLE_ENTITY;
    assert_about_families(&reply, refused, "new_head_needed", &[couple]);

    let child = json!([{"resident": budi, "relationship": "child"}]);
    let with = async |new_heads: Value| {
        let mut form = founding(&v, &[couple], &[(sutrisno, "head")], rt, "2026-11-20").await;
        form["new_heads"] = new_heads;
        v.send("regroups", &form).await
    };
    let follows = heads(&v, couple, wagiyem, child.clone()).await;
    let gone = heads(&v, couple, sutrisno, child).await;
    let nobody = heads(&v, couple, wagiyem, json!([])).await;
    // Nobody leaves Kartini's Family.
    let elsewhere = heads(&v, &v.alone["id"], &v.alone["members"][0]["id"], json!([])).await;
    for (new_heads, field, code) in [
        (json!([gone]), "new_heads.0.head", "invalid"),
        (json!([nobody]), "new_heads.0.relationships", "required"),
        (json!([follows, elsewhere]), "new_heads.1.family", "invalid"),
        (json!([follows, follows]), "new_heads.1.family", "invalid"),
    ] {
        assert_error(&with(new_heads).await, field, code);
    }
    let mut stale = follows.clone();
    stale["updated_at"] = v.alone["updated_at"].clone();
    let reply = with(json!([stale])).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");

    let mut form = founding(&v, &[couple], &[(sutrisno, "head")], rt, "2026-11-20").await;
    form["new_heads"] = json!([follows]);
    let change = v.record("regroups", &form).await;
    // Budi stayed the child, so nothing changed for him.
    assert_eq!(change["people"].as_array().unwrap().len(), 2);
    assert_eq!(
        v.members(couple).await,
        [
            line("Wagiyem", "active", "head"),
            line("Budi", "active", "child")
        ]
    );
    // Whose head stays is asked for none.
    let mut form = founding(&v, &[couple], &[(budi, "head")], rt, "2026-11-21").await;
    form["new_heads"] = json!([heads(&v, couple, wagiyem, json!([])).await]);
    let reply = v.send("regroups", &form).await;
    assert_error(&reply, "new_heads.0", "invalid");
}

/// A whole Family joins another and leaves its own empty, which is used again as
/// an Arrival uses one.
#[sqlx::test]
async fn a_family_joins_another_and_comes_back(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let kartini = &v.alone["members"][0]["id"];
    let (mawar, melati) = (v.h.rt(1, 1).await, v.h.rt(2, 1).await);
    let form = into_family(&v, couple, &[alone], &[(kartini, "head")], "2026-11-20").await;
    assert_error(&v.send("regroups", &form).await, "movers", "head_twice");
    // Her Family lived in Mawar for a while.
    v.record("moves", &moving(&v, &[alone], mawar, "2026-11-10").await)
        .await;
    let back = v
        .record("moves", &moving(&v, &[alone], melati, "2026-12-10").await)
        .await;
    let joining = [(kartini, "relative")];
    let form = into_family(&v, couple, &[alone], &joining, "2026-12-20").await;
    let joined = v.record("regroups", &form).await;
    assert_eq!(
        v.members(couple).await.pop().unwrap(),
        line("Kartini", "active", "relative")
    );
    assert_eq!(v.members(alone).await, []);
    assert_eq!(v.count("SELECT count(*) FROM families").await, 2);

    // Budi takes her empty Family. Not before it came to Melati: no one of his
    // ever lived in Mawar with it.
    let budi = &v.couple["members"][2]["id"];
    let form = into_family(&v, alone, &[couple], &[(budi, "child")], "2027-01-10").await;
    assert_error(&v.send("regroups", &form).await, "movers", "head_missing");
    let form = into_family(&v, alone, &[couple], &[(budi, "head")], "2026-12-09").await;
    assert_too_early(&v.send("regroups", &form).await, &back);
    let form = into_family(&v, alone, &[couple], &[(budi, "head")], "2027-01-10").await;
    let again = v.record("regroups", &form).await;
    let told = again["families"].as_array().unwrap();
    let told = told.iter().find(|one| one["family"]["id"] == *alone);
    assert_eq!(told.unwrap()["place_after"], Value::Null);
    // From then on it is his: who enters it or goes with it is bound as well.
    let mut birth = v.birth("2026-12-09").await;
    birth["family"] = alone.clone();
    birth["updated_at"] = v.family(alone).await["updated_at"].clone();
    assert_too_early(&v.send("births", &birth).await, &back);
    let form = moving(&v, &[alone], mawar, "2027-01-09").await;
    assert_too_early(&v.send("moves", &form).await, &again);

    // She may go back only from where she is.
    let form = into_family(&v, alone, &[couple], &[(kartini, "relative")], "2026-12-19").await;
    assert_too_early(&v.send("regroups", &form).await, &joined);
    let form = into_family(&v, alone, &[couple], &[(kartini, "relative")], "2027-01-11").await;
    v.record("regroups", &form).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 1, 0]),
            row("2026-12 Mawar", [4, 0, 1, 0, 1, 4]),
            row("2026-12 Melati", [0, 0, 1, 0, 1, 0]),
            row("2027-01 Mawar", [4, 0, 0, 0, 2, 2]),
            row("2027-01 Melati", [0, 0, 2, 0, 0, 2]),
        ]
    );
}

/// A household moved and left; an Arrival uses its Family where it was last.
/// Nobody new is counted where only the household before them lived.
#[sqlx::test]
async fn nobody_enters_a_family_before_the_last_move_of_who_had_it(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let (couple, melati) = (&v.couple["id"], v.h.rt(2, 1).await);
    let form = moving(&v, &[couple], melati, "2026-12-05").await;
    let moved = v.record("moves", &form).await;
    // While they live there, a child may have been born before the move.
    v.record("births", &v.birth("2026-11-28").await).await;
    let all = v.departure(&v.couple, "2026-12-10").await;
    v.record("departures", &all).await;

    // It is empty: a whole Family uses it again, and so does someone who joins
    // it as its head.
    let mut form = v.arrival(1, "2026-11-28").await;
    form["family"]["new"]["card_number"] = CARD.into();
    form["family"]["new"]["rt_id"] = json!(melati);
    assert_too_early(&v.send("arrivals", &form).await, &moved);
    let head = json!([person("Tini", "head")]);
    let form = v.joining("2026-11-28", head.clone()).await;
    assert_too_early(&v.send("arrivals", &form).await, &moved);
    let again = v
        .record("arrivals", &v.joining("2026-12-20", head).await)
        .await;
    assert_eq!(again["families"][0]["created"], false);
    assert_eq!(again["families"][0]["place_after"], Value::Null);

    let relative = json!([person("Tuti", "relative")]);
    let kartini = [(&v.alone["members"][0]["id"], "relative")];
    let alone = &v.alone["id"];
    for (kind, form) in [
        ("births", v.birth("2026-12-04").await),
        ("arrivals", v.joining("2026-12-04", relative.clone()).await),
        (
            "regroups",
            into_family(&v, couple, &[alone], &kartini, "2026-12-04").await,
        ),
    ] {
        assert_too_early(&v.send(kind, &form).await, &moved);
    }
    // From that day on it was in Melati all the time.
    v.record("arrivals", &v.joining("2026-12-05", relative).await)
        .await;
    // A move after that takes the new household along and binds nobody.
    let form = moving(&v, &[couple], v.h.rt(1, 1).await, "2027-01-05").await;
    v.record("moves", &form).await;
    v.record("births", &v.birth("2026-12-06").await).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 1, 0, 0, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [4, 0, 0, 0, 4, 0]),
            row("2026-12 Melati", [1, 1, 6, 0, 4, 4]),
            row("2027-01 Mawar", [0, 0, 3, 0, 0, 3]),
            row("2027-01 Melati", [4, 0, 0, 0, 3, 1]),
        ]
    );
}

/// The couple leaves in January, and Tini has had their Family since November.
/// Whoever is counted with it in December did not go along with her.
#[sqlx::test]
async fn a_family_used_again_moves_after_those_before_left(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let (couple, melati) = (&v.couple["id"], v.h.rt(2, 1).await);
    let all = v.departure(&v.couple, "2027-01-07").await;
    let left = v.record("departures", &all).await;
    let head = json!([person("Tini", "head")]);
    v.record("arrivals", &v.joining("2026-11-26", head).await)
        .await;
    for on in ["2026-12-24", "2027-01-06"] {
        let form = moving(&v, &[couple], melati, on).await;
        assert_too_early(&v.send("moves", &form).await, &left);
    }
    let form = moving(&v, &[couple], melati, "2027-01-07").await;
    v.record("moves", &form).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [4, 0, 0, 0, 0, 4]),
            row("2026-12 Melati", [1, 0, 0, 0, 0, 1]),
            row("2027-01 Mawar", [4, 0, 0, 0, 4, 0]),
            row("2027-01 Melati", [1, 0, 1, 0, 0, 2]),
        ]
    );
}

/// As above, but the one who left last only went to another Family.
#[sqlx::test]
async fn a_family_used_again_moves_after_those_who_joined_another(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let budi = [(&v.couple["members"][2]["id"], "relative")];
    let form = into_family(&v, alone, &[couple], &budi, "2027-01-10").await;
    let joined = v.record("regroups", &form).await;
    let others = v.departure(&v.couple, "2027-01-07").await;
    v.record("departures", &others).await;
    let head = json!([person("Tini", "head")]);
    v.record("arrivals", &v.joining("2026-11-26", head).await)
        .await;
    for on in ["2026-12-24", "2027-01-08"] {
        let form = moving(&v, &[couple], v.h.rt(2, 1).await, on).await;
        assert_too_early(&v.send("moves", &form).await, &joined);
    }
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2027-01-10").await;
    v.record("moves", &form).await;

    // Who comes and goes in Tini's household binds no move, as ever.
    let relative = json!([person("Tuti", "relative")]);
    let tuti = v
        .record("arrivals", &v.joining("2026-12-20", relative).await)
        .await;
    let mut departure = v.departure(&v.couple, "2027-01-15").await;
    departure["residents"] = json!([tuti["people"][0]["id"]]);
    v.record("departures", &departure).await;
    let form = moving(&v, &[couple], v.h.rt(1, 1).await, "2027-01-12").await;
    v.record("moves", &form).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 1, 0, 0, 4]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [4, 0, 1, 0, 0, 5]),
            row("2026-12 Melati", [1, 0, 0, 0, 0, 1]),
            // All five leave Mawar, two of them the Village; Tini comes back.
            row("2027-01 Mawar", [5, 0, 1, 0, 5, 1]),
            row("2027-01 Melati", [1, 0, 3, 0, 2, 2]),
        ]
    );
}

/// The refusal above, seen from the other side: were such a move recorded, the
/// check of every recorded change would find those it takes along.
#[sqlx::test]
async fn the_harness_finds_who_never_went_along(pool: PgPool) {
    let mut v = Village::new(pool).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let couple = &v.couple["id"];
    let all = v.departure(&v.couple, "2027-01-07").await;
    v.record("departures", &all).await;
    let head = json!([person("Tini", "head")]);
    v.record("arrivals", &v.joining("2026-11-26", head).await)
        .await;
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2027-01-07").await;
    v.record("moves", &form).await;
    v.run("UPDATE population_changes SET happened_on = '2026-12-24' WHERE kind = 'move'")
        .await;

    let id = |value: &Value| value.as_str().unwrap().parse::<Uuid>().unwrap();
    let melati = id(&v.alone["place"]["hamlet_id"]);
    let mut household: Vec<Uuid> = (0..3).map(|n| id(&v.couple["members"][n]["id"])).collect();
    household.sort_unstable();
    let expected: Vec<_> = household
        .into_iter()
        .map(|resident| (date!(2026 - 12 - 31), resident, melati))
        .collect();
    assert_eq!(v.misplaced(&v.months().await).await, expected);
}

#[sqlx::test]
async fn a_regroup_has_its_place_in_the_order(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let budi = &v.couple["members"][2]["id"];
    let rt = v.h.rt(2, 1).await;
    v.run("UPDATE residents SET birth_date = '2026-11-02' WHERE name = 'Budi'")
        .await;
    let form = founding(&v, &[couple], &[(budi, "head")], rt, "2026-11-01").await;
    let reply = v.send("regroups", &form).await;
    assert_error(&reply, "header.happened_on", "invalid");
    let form = founding(&v, &[couple], &[(budi, "head")], rt, "2026-11-10").await;
    let split = v.record("regroups", &form).await;
    let founded = &form["target"]["new"]["id"];

    // It was the last change of his place, and it made the Family.
    let family = v.family(founded).await;
    let death = v.death(&family, 0, "2026-11-09").await;
    assert_too_early(&v.send("deaths", &death).await, &split);
    let form = into_family(&v, couple, &[founded], &[(budi, "child")], "2026-11-09").await;
    assert_too_early(&v.send("regroups", &form).await, &split);
    let kartini = &v.alone["members"][0]["id"];
    let joining = [(kartini, "relative")];
    let form = into_family(&v, founded, &[&v.alone["id"]], &joining, "2026-11-09").await;
    assert_too_early(&v.send("regroups", &form).await, &split);
    let form = moving(&v, &[founded], v.h.rt(1, 1).await, "2026-11-09").await;
    assert_too_early(&v.send("moves", &form).await, &split);
    let form = into_family(&v, couple, &[founded], &[(budi, "child")], "2026-11-10").await;
    v.record("regroups", &form).await;
}

#[sqlx::test]
async fn a_regroup_that_cannot_be(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let kartini = &v.alone["members"][0]["id"];
    let rt = v.h.rt(1, 1).await;
    let changed = async |edit: &dyn Fn(&mut Value)| {
        let mut form = founding(&v, &[couple], &[(budi, "head")], rt, "2026-11-20").await;
        edit(&mut form);
        v.send("regroups", &form).await
    };
    // Beside Budi, who heads it.
    let and = |resident: &Value, relationship: &str| {
        let other = json!({"resident": resident, "relationship": relationship});
        json!([{"resident": budi, "relationship": "head"}, other])
    };
    let reply = changed(&|form| form["movers"] = json!([])).await;
    assert_error(&reply, "movers", "required");
    // Twice, of a Family that is not named, and nobody.
    for other in [budi, kartini, &json!(Uuid::new_v4())] {
        let reply = changed(&|form| form["movers"] = and(other, "relative")).await;
        assert_error(&reply, "movers.1.resident", "invalid");
    }
    let reply = changed(&|form| form["movers"][0]["relationship"] = "child".into()).await;
    assert_error(&reply, "movers", "head_missing");
    let reply = changed(&|form| form["movers"] = and(wagiyem, "head")).await;
    assert_error(&reply, "movers", "head_twice");
    let source = as_read(&v, couple).await;
    for (sources, code) in [
        (json!([]), "required"),
        (json!([source, source]), "invalid"),
        // Nobody goes from the second.
        (json!([source, as_read(&v, alone).await]), "invalid"),
        (json!(vec![&source; 41]), "too_many_items"),
    ] {
        let reply = changed(&|form| form["sources"] = sources.clone()).await;
        assert_error(&reply, "sources", code);
    }
    let new = |field: &'static str, value: Value| {
        move |form: &mut Value| form["target"]["new"][field] = value.clone()
    };
    for (field, value, code) in [
        ("card_number", json!(CARD), "card_number_taken"),
        ("card_number", json!("99"), "card_number_format"),
        ("address", json!(format!("Rumah {CARD}")), "number_in_text"),
        ("rt_id", json!(Uuid::new_v4()), "rt_unknown"),
    ] {
        let reply = changed(&new(field, value)).await;
        assert_error(&reply, field, code);
    }
    // Someone else made the Family that has this id.
    let reply = changed(&new("id", alone.clone())).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    // A NIK is not the number of the card it stands on.
    let mut form = founding(&v, &[couple], &[(sutrisno, "head")], rt, "2026-11-20").await;
    form["target"]["new"]["card_number"] = SUTRISNO.into();
    form["new_heads"] = json!([heads(
        &v,
        couple,
        wagiyem,
        json!([{"resident": budi, "relationship": "child"}])
    )
    .await]);
    let reply = v.send("regroups", &form).await;
    assert_error(&reply, "movers.0.nik", "nik_is_card_number");

    // Into a Family that is there: stale, nobody's, and the one they are in.
    let joining = [(budi, "relative")];
    let mut form = into_family(&v, alone, &[couple], &joining, "2026-11-20").await;
    form["target"]["existing"]["updated_at"] = v.couple["updated_at"].clone();
    form["sources"][0]["updated_at"] = v.alone["updated_at"].clone();
    let reply = v.send("regroups", &form).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");
    let stale = reply.body["about"]["family_ids"].as_array().unwrap();
    assert!(stale.len() == 2 && stale.contains(couple) && stale.contains(alone));
    form = into_family(&v, alone, &[couple], &joining, "2026-11-20").await;
    form["target"]["existing"]["family"] = json!(Uuid::new_v4());
    let reply = v.send("regroups", &form).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "family_not_found");
    let form = into_family(&v, couple, &[couple], &joining, "2026-11-20").await;
    assert_error(&v.send("regroups", &form).await, "sources", "invalid");
    // The card holds forty.
    let many: Vec<Value> = (0..39).map(|_| person("Tuti", "relative")).collect();
    let mut arrival = v.joining("2026-11-20", many.into()).await;
    arrival["family"]["join"]["family"] = alone.clone();
    arrival["family"]["join"]["updated_at"] = v.alone["updated_at"].clone();
    v.record("arrivals", &arrival).await;
    let form = into_family(&v, alone, &[couple], &joining, "2026-11-20").await;
    assert_error(&v.send("regroups", &form).await, "movers", "too_many_items");

    v.run("UPDATE region_units SET is_active = false WHERE level = 'rt'")
        .await;
    assert_error(&changed(&|_| {}).await, "rt_id", "rt_inactive");
    assert_error(&v.send("regroups", &form).await, "rt_id", "rt_inactive");
    // Who died or left does not change Family.
    v.run("UPDATE region_units SET is_active = true").await;
    v.record("deaths", &v.death(&v.couple, 2, "2026-11-20").await)
        .await;
    let reply = changed(&|_| {}).await;
    assert_error(&reply, "movers.0.resident", "invalid");
}

#[sqlx::test]
async fn a_repeated_save_is_one_change(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let form = moving(&v, &[couple, alone], v.h.rt(1, 1).await, "2026-11-20").await;
    repeats(&v, "moves", &form, 4).await;
    let budi = [(&v.couple["members"][2]["id"], "head")];
    let split = founding(&v, &[couple], &budi, v.h.rt(1, 2).await, "2026-11-20").await;
    repeats(&v, "regroups", &split, 4).await;
    let founded = &split["target"]["new"]["id"];
    let budi = [(&v.couple["members"][2]["id"], "child")];
    let join = into_family(&v, couple, &[founded], &budi, "2026-11-20").await;
    repeats(&v, "regroups", &join, 4).await;
    // Both forms are out of date by now, and still the saves that made theirs.
    for (kind, form) in [("moves", &form), ("regroups", &split)] {
        let reply = v.send(kind, form).await;
        assert_eq!(reply.status, StatusCode::OK, "{kind}: {}", reply.body);
    }
}

/// Two Users with the same Family open: one of them is told to load it again.
#[sqlx::test]
async fn two_at_once_do_not_both_change_a_family(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let there = moving(&v, &[couple, alone], v.h.rt(1, 1).await, "2026-11-20").await;
    let budi = [(&v.couple["members"][2]["id"], "relative")];
    let join = into_family(&v, alone, &[couple], &budi, "2026-11-20").await;
    let (one, two) = tokio::join!(v.send("moves", &there), v.send("regroups", &join));
    let mut statuses = [one.status, two.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(v.count("SELECT count(*) FROM population_changes").await, 1);
    v.agrees().await;
}

#[sqlx::test]
async fn nothing_moves_before_the_lock(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, rt) = (&v.couple["id"], v.h.rt(1, 1).await);
    let budi = [(&v.couple["members"][2]["id"], "head")];
    let bodies = [
        ("moves", moving(&v, &[couple], rt, "2026-11-20").await),
        (
            "regroups",
            founding(&v, &[couple], &budi, rt, "2026-11-20").await,
        ),
    ];
    let undo = format!("{BASELINE}/undo");
    let reply = v.h.post(&undo, &v.admin, json!({})).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    for (kind, body) in bodies {
        let reply = v.send(kind, &body).await;
        assert_problem(&reply, StatusCode::CONFLICT, "population_not_locked");
    }
}

#[sqlx::test]
async fn a_move_leaves_a_trace_without_a_name(pool: PgPool) {
    let v = Village::new(pool).await;
    let logs = common::capture_logs();
    let couple = &v.couple["id"];
    let id = |n: usize| v.couple["members"][n]["id"].as_str().unwrap();
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| id(n).parse::<Uuid>().unwrap());
    v.run("DELETE FROM audit_entries").await;
    let form = moving(&v, &[couple], v.h.rt(1, 1).await, "2026-11-20").await;
    let moved = v.record("moves", &form).await;
    let movers = [(&json!(sutrisno), "head"), (&json!(budi), "child")];
    let mut form = founding(&v, &[couple], &movers, v.h.rt(1, 2).await, "2026-11-20").await;
    form["new_heads"] = json!([heads(&v, couple, &json!(wagiyem), json!([])).await]);
    let split = v.record("regroups", &form).await;

    let entries: Vec<(String, String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT action || ' ' || object_type, object_id, summary, changes, resident_ids
         FROM audit_entries ORDER BY id",
    )
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let recorded = |change: &Value, summary: &str, residents: Vec<Uuid>| {
        let id = change["id"].as_str().unwrap().to_owned();
        let what = "create population_change".to_owned();
        (what, id, summary.to_owned(), json!([]), residents)
    };
    let changes = json!([{
        "field": "relationship", "before": "wife", "after": "head", "sensitive": true,
    }]);
    assert_eq!(
        entries,
        [
            // Whoever went along finds it in their history (D-94).
            recorded(
                &moved,
                "Recorded an internal move",
                vec![sutrisno, wagiyem, budi]
            ),
            recorded(&split, "Recorded a split or join", vec![sutrisno, budi]),
            (
                "update resident".to_owned(),
                wagiyem.to_string(),
                "Updated resident".to_owned(),
                changes,
                vec![wagiyem],
            ),
        ]
    );
    let output = logs.text();
    for name in ["Sutrisno", SUTRISNO] {
        assert!(!output.contains(name), "{name}");
    }
}
