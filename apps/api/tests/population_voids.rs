//! The void of a dated change (D-69, D-72, D-73, D-80, D-81, D-92).

mod common;
mod population_harness;

use axum::http::StatusCode;
use population_harness::{
    CARD, FAMILIES, Reply, SUTRISNO, WAGIYEM, assert_problem,
    locked::{
        CHANGES, Village, as_read, assert_error, assert_too_early, corrected, founding, header,
        heads, into_family, line, moving, person, row,
    },
};
use pranata::access::Permission;
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::datetime;
use uuid::Uuid;

const RESIDENTS: &str = "/api/admin/population/residents";
/// Of nobody until a test gives them to someone.
const NEW_CARD: &str = "9999990101200002";
const NEWCOMER: &str = "9999995708900003";

/// Everyone who is or was here and every Family they are in, field by field but
/// for the tokens.
async fn everyone(v: &Village) -> (Value, Value) {
    sqlx::query_as(
        "SELECT (SELECT jsonb_agg(to_jsonb(r) ORDER BY r.id)
                 FROM residents r WHERE NOT r.entry_voided),
                (SELECT jsonb_agg(to_jsonb(f) - 'updated_at' ORDER BY f.id)
                 FROM families f
                 WHERE EXISTS (SELECT 1 FROM residents r
                               WHERE r.family_id = f.id AND NOT r.entry_voided))",
    )
    .fetch_one(&v.h.pool)
    .await
    .unwrap()
}

fn uuid(value: &Value) -> Uuid {
    value.as_str().unwrap().parse().unwrap()
}

/// The refusal names the change that has to go first.
#[track_caller]
fn assert_newer(reply: &Reply, change: &Value) {
    assert_problem(reply, StatusCode::CONFLICT, "newer_change");
    assert_eq!(
        reply.body["about"],
        json!({"change_id": change["id"], "date": change["happened_on"]})
    );
}

/// The refusal names whose relationship is asked for, in any order.
#[track_caller]
fn assert_asks(reply: &Reply, family: &Value, people: &[&Value]) {
    assert_problem(reply, StatusCode::CONFLICT, "relationships_needed");
    let about = &reply.body["about"];
    let mut asked: Vec<Uuid> = about["resident_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(uuid)
        .collect();
    let mut expected: Vec<Uuid> = people.iter().map(|id| uuid(id)).collect();
    asked.sort_unstable();
    expected.sort_unstable();
    assert_eq!(asked, expected);
    assert_eq!(about["family_ids"], json!([family]));
}

/// Void with an answer to who is what.
async fn void_with(v: &Village, change: &Value, relationships: &[(&Value, &str)]) -> Reply {
    let relationships: Vec<Value> = relationships
        .iter()
        .map(|(resident, relationship)| json!({"resident": resident, "relationship": relationship}))
        .collect();
    let body = json!({"reason": "Salah catat", "relationships": relationships});
    let reply = v.void(change, body).await;
    if reply.status == StatusCode::OK {
        v.agrees().await;
    }
    reply
}

/// One member of the couple's Family leaves the Village.
async fn leaves(v: &Village, resident: &Value, on: &str) -> Value {
    let mut form = v.departure(&v.couple, on).await;
    form["residents"] = json!([resident]);
    form
}

/// The death of Sutrisno, after whom Wagiyem heads the Family and Budi is a
/// relative of hers.
async fn death_of_the_head(v: &Village, on: &str) -> Value {
    let [wagiyem, budi] = [1, 2].map(|n| &v.couple["members"][n]["id"]);
    let mut death = v.death(&v.couple, 0, on).await;
    let others = json!([{"resident": budi, "relationship": "relative"}]);
    death["new_head"] = heads(v, &v.couple["id"], wagiyem, others).await;
    death
}

/// Budi marries Kartini, on a new card in Mawar.
async fn marriage(v: &Village, on: &str) -> Value {
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let (budi, kartini) = (&v.couple["members"][2]["id"], &v.alone["members"][0]["id"]);
    let movers = [(budi, "head"), (kartini, "wife")];
    let rt = v.h.rt(1, 1).await;
    let mut form = founding(v, &[couple, alone], &movers, rt, on).await;
    form["target"]["new"]["card_number"] = NEW_CARD.into();
    form
}

/// Wagiyem comes back under other data as the head of a new Family, with someone
/// who was never here.
async fn return_of_wagiyem(v: &Village, on: &str) -> Value {
    let mut wagiyem = person("Wagiyem Lestari", "head");
    wagiyem["nik"] = WAGIYEM.into();
    wagiyem["citizenship"] = "wna".into();
    wagiyem["notes"] = "Baru kembali".into();
    let mut form = v.arrival(2, on).await;
    form["family"]["new"]["card_number"] = NEW_CARD.into();
    form["family"]["new"]["members"] = json!([wagiyem, person("Tini", "relative")]);
    form["returning"] = json!([v.couple["members"][1]["id"]]);
    form
}

/// A form of each of the six kinds, with where it is sent. Wagiyem left before
/// she comes back.
async fn one_of(v: &Village, kind: &str, on: &str) -> (&'static str, Value) {
    match kind {
        "birth" => ("births", v.birth(on).await),
        "death" => ("deaths", death_of_the_head(v, on).await),
        "arrival" => ("arrivals", return_of_wagiyem(v, on).await),
        "departure" => ("departures", v.departure(&v.couple, on).await),
        "move" => {
            let rt = v.h.rt(2, 1).await;
            let mut form = moving(v, &[&v.couple["id"]], rt, on).await;
            form["address"] = "Jl. Kenanga 2".into();
            ("moves", form)
        }
        _ => ("regroups", marriage(v, on).await),
    }
}

#[sqlx::test]
async fn each_kind_is_voided_and_everybody_is_as_before(pool: PgPool) {
    let v = Village::new(pool).await;
    for kind in ["birth", "death", "departure", "move", "regroup", "arrival"] {
        if kind == "arrival" {
            let gone = leaves(&v, &v.couple["members"][1]["id"], "2026-11-10").await;
            v.record("departures", &gone).await;
        }
        let (before, rows) = (everyone(&v).await, v.rows().await);
        let (path, form) = one_of(&v, kind, "2026-11-20").await;
        let change = v.record(path, &form).await;
        assert_eq!(change["voided"], Value::Null);
        assert_ne!(everyone(&v).await, before, "{kind}");
        let token = v.family(&v.couple["id"]).await["updated_at"].clone();

        let voided = v.voided(&change).await;
        assert_eq!(everyone(&v).await, before, "{kind}");
        // Nor does a month that is open tell of it.
        assert_eq!(v.rows().await, rows, "{kind}");
        assert_ne!(v.family(&v.couple["id"]).await["updated_at"], token);
        assert_eq!(voided["kind"], kind);
        assert_eq!(
            voided["voided"],
            json!({"at": "2026-11-25T08:00:00Z", "reason": "Salah catat"})
        );
        let path = format!("{CHANGES}/{}", change["id"].as_str().unwrap());
        assert_eq!(v.h.get(&path, &v.admin).await.body, voided);
        let reply = v.void(&change, json!({"reason": "Lagi"})).await;
        assert_problem(&reply, StatusCode::CONFLICT, "already_voided");
    }
}

/// What a stored month counted stays there; the first open one counts the
/// opposite.
#[sqlx::test]
async fn each_kind_is_voided_after_its_month_was_stored(pool: PgPool) {
    let mut v = Village::new(pool).await;
    // The month in which it happens, the moment of its void in the next one, and
    // what that month counts then.
    let months = [
        (
            "birth",
            "2026-11",
            datetime!(2026-12-10 03:00 UTC),
            vec![row("2026-12 Mawar", [4, 0, 0, 0, 1, 3])],
        ),
        (
            "death",
            "2026-12",
            datetime!(2027-01-10 03:00 UTC),
            vec![row("2027-01 Mawar", [2, 0, 1, 0, 0, 3])],
        ),
        (
            "departure",
            "2027-01",
            datetime!(2027-02-10 03:00 UTC),
            vec![row("2027-02 Mawar", [0, 0, 3, 0, 0, 3])],
        ),
        (
            "move",
            "2027-02",
            datetime!(2027-03-10 03:00 UTC),
            vec![
                row("2027-03 Mawar", [0, 0, 3, 0, 0, 3]),
                row("2027-03 Melati", [4, 0, 0, 0, 3, 1]),
            ],
        ),
        (
            "regroup",
            "2027-03",
            datetime!(2027-04-10 03:00 UTC),
            vec![
                row("2027-04 Mawar", [4, 0, 0, 0, 1, 3]),
                row("2027-04 Melati", [0, 0, 1, 0, 0, 1]),
            ],
        ),
        (
            "arrival",
            "2027-04",
            datetime!(2027-05-10 03:00 UTC),
            vec![row("2027-05 Mawar", [4, 0, 0, 0, 2, 2])],
        ),
    ];
    for (kind, month, later, expected) in months {
        let on = format!("{month}-10");
        if kind == "arrival" {
            let gone = leaves(&v, &v.couple["members"][1]["id"], &on).await;
            v.record("departures", &gone).await;
        }
        let before = everyone(&v).await;
        let (path, form) = one_of(&v, kind, &on).await;
        let change = v.record(path, &form).await;
        v.later(later).await;
        v.store_month().await;
        v.voided(&change).await;
        assert_eq!(everyone(&v).await, before, "{kind}");
        let rows = v.rows().await;
        for one in expected {
            assert!(rows.contains(&one), "{kind}: {rows:?}");
        }
    }
    // The last void counts once, in May.
    v.later(datetime!(2027-06-10 03:00 UTC)).await;
    v.store_month().await;
    assert_eq!(
        v.rows().await,
        [
            row("2027-06 Mawar", [2, 0, 0, 0, 0, 2]),
            row("2027-06 Melati", [1, 0, 0, 0, 0, 1]),
        ]
    );
}

#[sqlx::test]
async fn the_newest_goes_first(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let budi = &v.couple["members"][2]["id"];
    let melati = v.h.rt(2, 1).await;
    let before = everyone(&v).await;

    // Of one person, across two kinds. The Family's move is none of theirs.
    let form = into_family(&v, alone, &[couple], &[(budi, "relative")], "2026-11-10").await;
    let joined = v.record("regroups", &form).await;
    let death = v
        .record("deaths", &v.death(&v.alone, 1, "2026-11-20").await)
        .await;
    let reason = || json!({"reason": "Salah catat"});
    assert_newer(&v.void(&joined, reason()).await, &death);
    v.voided(&death).await;
    v.voided(&joined).await;
    assert_eq!(everyone(&v).await, before);

    // Of a Family that moved, whatever happened in it since.
    let first = moving(&v, &[couple], v.h.rt(1, 1).await, "2026-11-10").await;
    let first = v.record("moves", &first).await;
    let second = moving(&v, &[couple], melati, "2026-11-12").await;
    let second = v.record("moves", &second).await;
    assert_newer(&v.void(&first, reason()).await, &second);
    let birth = v.record("births", &v.birth("2026-11-13").await).await;
    assert_newer(&v.void(&second, reason()).await, &birth);
    // Of several, the one that is to go next.
    assert_newer(&v.void(&first, reason()).await, &birth);
    v.voided(&birth).await;
    v.voided(&second).await;
    v.voided(&first).await;
    assert_eq!(everyone(&v).await, before);

    // Of a Family that it created: someone who had no part in it comes.
    let founded = v
        .record("regroups", &marriage(&v, "2026-11-10").await)
        .await;
    let family = json!({"id": founded["people"][0]["after"]["family"]});
    let mut birth = v.birth("2026-11-20").await;
    birth["family"] = family["id"].clone();
    birth["updated_at"] = v.family(&family["id"]).await["updated_at"].clone();
    let birth = v.record("births", &birth).await;
    assert_newer(&v.void(&founded, reason()).await, &birth);
    v.voided(&birth).await;
    v.voided(&founded).await;
    assert_eq!(everyone(&v).await, before);
}

/// Who enters or leaves a Family is voided while the Family moves on: they never
/// went along, or they did.
#[sqlx::test]
async fn a_later_move_does_not_stand_in_the_way(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let couple = &v.couple["id"].clone();
    let budi = &v.couple["members"][2]["id"].clone();
    let melati = v.h.rt(2, 1).await;
    let birth = v.record("births", &v.birth("2026-11-10").await).await;
    let gone = v
        .record("departures", &leaves(&v, budi, "2026-11-11").await)
        .await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    let form = moving(&v, &[couple], melati, "2027-01-10").await;
    let moved = v.record("moves", &form).await;
    // The child who was never born left no trace, and Budi moved in January.
    v.voided(&birth).await;
    v.voided(&gone).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-11 Mawar", [3, 0, 0, 0, 0, 3]),
            row("2026-11 Melati", [1, 0, 0, 0, 0, 1]),
            row("2026-12 Mawar", [3, 0, 0, 0, 0, 3]),
            row("2026-12 Melati", [1, 0, 0, 0, 0, 1]),
            row("2027-01 Mawar", [3, 0, 0, 0, 3, 0]),
            row("2027-01 Melati", [1, 0, 3, 0, 0, 4]),
        ]
    );
    // Whoever is in it now goes back with it.
    v.voided(&moved).await;
    assert_eq!(v.family(couple).await["place"], v.couple["place"]);
}

/// The same after November was stored: the voids count in December, before the
/// move of January, which names the child.
#[sqlx::test]
async fn a_counted_entry_is_voided_before_a_later_move(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let couple = &v.couple["id"].clone();
    let birth = v.record("births", &v.birth("2026-11-10").await).await;
    v.later(datetime!(2027-01-20 03:00 UTC)).await;
    v.store_month().await;
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2027-01-10").await;
    v.record("moves", &form).await;
    v.voided(&birth).await;
    assert_eq!(
        v.rows().await,
        [
            row("2026-12 Mawar", [4, 0, 0, 0, 1, 3]),
            row("2026-12 Melati", [1, 0, 0, 0, 0, 1]),
            row("2027-01 Mawar", [3, 0, 0, 0, 3, 0]),
            row("2027-01 Melati", [1, 0, 3, 0, 0, 4]),
        ]
    );
}

/// Nobody returns to a Family that is another household's by now, and one that
/// was used again goes back only as long as nothing else happened in it.
#[sqlx::test]
async fn a_family_that_was_used_again(pool: PgPool) {
    let v = Village::new(pool).await;
    let budi = &v.couple["members"][2]["id"];
    let before = everyone(&v).await;
    let some = v
        .record("departures", &leaves(&v, budi, "2026-11-05").await)
        .await;
    let all = v
        .record("departures", &v.departure(&v.couple, "2026-11-10").await)
        .await;
    // Tini has it now, in another RT.
    let mut again = v.arrival(2, "2026-11-12").await;
    again["family"]["new"]["card_number"] = CARD.into();
    let again = v.record("arrivals", &again).await;
    let reason = || json!({"reason": "Salah catat"});
    assert_newer(&v.void(&all, reason()).await, &again);
    assert_newer(&v.void(&some, reason()).await, &again);
    let tuti = json!([person("Tuti", "relative")]);
    let tuti = v
        .record("arrivals", &v.joining("2026-11-13", tuti).await)
        .await;
    assert_newer(&v.void(&again, reason()).await, &tuti);

    v.voided(&tuti).await;
    v.voided(&again).await;
    let family = v.family(&v.couple["id"]).await;
    assert_eq!(family["place"], v.couple["place"]);
    assert_eq!(family["address"], "Jl. Melati 7");
    assert!(family["card_number_masked"].is_string());
    v.voided(&all).await;
    v.voided(&some).await;
    assert_eq!(everyone(&v).await, before);
}

/// A correction can leave a Family with only someone whose entry is wrong. Who
/// enters it then would, without them, have used it again.
#[sqlx::test]
async fn a_family_that_only_the_voided_lived_in(pool: PgPool) {
    let v = Village::new(pool).await;
    let alone = &v.alone["id"];
    let budi = &v.couple["members"][2]["id"];
    let form = into_family(
        &v,
        alone,
        &[&v.couple["id"]],
        &[(budi, "relative")],
        "2026-11-05",
    )
    .await;
    let joined = v.record("regroups", &form).await;
    corrected(&v, alone, |form| {
        form["members"][0]["relationship"] = "relative".into();
        form["members"][1]["relationship"] = "head".into();
    })
    .await;
    let mut gone = v.departure(&v.alone, "2026-11-10").await;
    gone["residents"] = json!([v.alone["members"][0]["id"]]);
    v.record("departures", &gone).await;
    let mut tuti = v
        .joining("2026-11-08", json!([person("Tuti", "relative")]))
        .await;
    tuti["family"]["join"]["family"] = alone.clone();
    tuti["family"]["join"]["updated_at"] = v.family(alone).await["updated_at"].clone();
    let tuti = v.record("arrivals", &tuti).await;
    let reply = v.void(&joined, json!({"reason": "Salah catat"})).await;
    assert_newer(&reply, &tuti);
    // Without her nobody relies on him.
    v.voided(&tuti).await;
    v.voided(&joined).await;
    assert_eq!(
        v.members(alone).await,
        [line("Kartini", "left", "relative")]
    );
    assert_eq!(
        v.members(&v.couple["id"]).await[2],
        line("Budi", "active", "child")
    );
}

#[sqlx::test]
async fn a_head_who_returns_to_another_head(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let death = v
        .record("deaths", &death_of_the_head(&v, "2026-11-20").await)
        .await;
    // Budi heads the Family by a correction, and Wagiyem is his mother.
    corrected(&v, couple, |form| {
        form["members"][1]["relationship"] = "parent".into();
        form["members"][2]["relationship"] = "head".into();
    })
    .await;
    let before = everyone(&v).await;
    let reply = v.void(&death, json!({"reason": "Salah catat"})).await;
    assert_asks(&reply, couple, &[sutrisno, wagiyem, budi]);
    // Everyone is asked about, and one of them is the head.
    let some = [(sutrisno, "head"), (wagiyem, "wife")];
    let reply = void_with(&v, &death, &some).await;
    assert_asks(&reply, couple, &[sutrisno, wagiyem, budi]);
    let kartini = &v.alone["members"][0]["id"];
    let more = [
        (sutrisno, "head"),
        (wagiyem, "wife"),
        (budi, "child"),
        (kartini, "other"),
    ];
    let reply = void_with(&v, &death, &more).await;
    assert_asks(&reply, couple, &[sutrisno, wagiyem, budi]);
    for (is, code) in [("child", "head_missing"), ("head", "head_twice")] {
        let given = [(sutrisno, is), (wagiyem, "wife"), (budi, is)];
        assert_error(&void_with(&v, &death, &given).await, "relationships", code);
    }
    assert_eq!(everyone(&v).await, before);

    let given = [(budi, "child"), (sutrisno, "head"), (wagiyem, "wife")];
    let reply = void_with(&v, &death, &given).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        v.members(couple).await,
        [
            line("Sutrisno", "active", "head"),
            line("Wagiyem", "active", "wife"),
            line("Budi", "active", "child"),
        ]
    );
}

/// What was corrected since stays, and nobody is asked while there is one head.
#[sqlx::test]
async fn a_relationship_that_was_corrected_stays(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let budi = &v.couple["members"][2]["id"];
    let death = v
        .record("deaths", &death_of_the_head(&v, "2026-11-20").await)
        .await;
    corrected(&v, couple, |form| {
        form["members"][2]["relationship"] = "other".into();
    })
    .await;
    // An answer that nobody asked for.
    let reply = void_with(&v, &death, &[(budi, "child")]).await;
    assert_error(&reply, "relationships", "invalid");
    v.voided(&death).await;
    assert_eq!(
        v.members(couple).await,
        [
            line("Sutrisno", "active", "head"),
            line("Wagiyem", "active", "wife"),
            line("Budi", "active", "other"),
        ]
    );
}

#[sqlx::test]
async fn someone_returns_alone(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let some = v
        .record("departures", &leaves(&v, budi, "2026-11-05").await)
        .await;
    let rest = v
        .record("departures", &v.departure(&v.couple, "2026-11-10").await)
        .await;
    let reply = v.void(&some, json!({"reason": "Salah catat"})).await;
    assert_asks(&reply, couple, &[budi]);
    let reply = void_with(&v, &some, &[(budi, "head")]).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        v.members(couple).await,
        [
            line("Sutrisno", "left", "head"),
            line("Wagiyem", "left", "wife"),
            line("Budi", "active", "head"),
        ]
    );
    // Now the others come back to him.
    let reply = v.void(&rest, json!({"reason": "Salah catat"})).await;
    assert_asks(&reply, couple, &[sutrisno, wagiyem, budi]);
    let given = [(sutrisno, "head"), (wagiyem, "wife"), (budi, "child")];
    let reply = void_with(&v, &rest, &given).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(
        v.members(couple).await[0],
        line("Sutrisno", "active", "head")
    );
}

/// Those who stay when a wrong entry goes need a head too.
#[sqlx::test]
async fn the_voided_was_the_head(pool: PgPool) {
    let v = Village::new(pool).await;
    let alone = &v.alone["id"];
    let kartini = &v.alone["members"][0]["id"];
    let mut tuti = v
        .joining("2026-11-08", json!([person("Tuti", "relative")]))
        .await;
    tuti["family"]["join"]["family"] = alone.clone();
    tuti["family"]["join"]["updated_at"] = v.family(alone).await["updated_at"].clone();
    let tuti = v.record("arrivals", &tuti).await;
    corrected(&v, alone, |form| {
        form["members"][0]["relationship"] = "relative".into();
        form["members"][1]["relationship"] = "head".into();
    })
    .await;
    let reply = v.void(&tuti, json!({"reason": "Salah catat"})).await;
    assert_asks(&reply, alone, &[kartini]);
    let reply = void_with(&v, &tuti, &[(kartini, "head")]).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(v.members(alone).await, [line("Kartini", "active", "head")]);
}

/// The names on a card in their order, and no two in one place.
async fn card(v: &Village, family: &Value) -> Vec<String> {
    let shared = v
        .count(
            "SELECT count(*) FROM (SELECT FROM residents WHERE NOT entry_voided
                                   GROUP BY family_id, position HAVING count(*) > 1) shared",
        )
        .await;
    let members = v.members(family).await;
    assert_eq!(shared, 0, "{members:?}");
    members.into_iter().map(|(name, ..)| name).collect()
}

/// Someone of the couple's Family joins Kartini's.
async fn joins_kartini(v: &Village, resident: &Value, on: &str) -> Value {
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let form = into_family(v, alone, &[couple], &[(resident, "relative")], on).await;
    v.record("regroups", &form).await
}

/// A correction in between, which leaves the order as it is, moves nobody away
/// from the place that is kept for who went.
#[sqlx::test]
async fn who_returns_has_their_place_on_the_card(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [wagiyem, budi] = [1, 2].map(|n| &v.couple["members"][n]["id"]);
    v.record("births", &v.birth("2026-11-05").await).await;
    for (newest_first, address) in [(true, "Jl. Melati 1"), (false, "Jl. Melati 2")] {
        let one = joins_kartini(&v, wagiyem, "2026-11-10").await;
        let two = joins_kartini(&v, budi, "2026-11-11").await;
        corrected(&v, couple, |form| form["address"] = address.into()).await;
        assert_eq!(card(&v, couple).await, ["Sutrisno", "Sari"]);
        let (first, last) = if newest_first { (two, one) } else { (one, two) };
        v.voided(&first).await;
        v.voided(&last).await;
        let as_before = ["Sutrisno", "Wagiyem", "Budi", "Sari"];
        assert_eq!(card(&v, couple).await, as_before);
    }
    // With only one who goes, Budi would get her place.
    let one = joins_kartini(&v, wagiyem, "2026-11-10").await;
    corrected(&v, couple, |form| form["address"] = "Jl. Melati 9".into()).await;
    v.voided(&one).await;
    let as_before = ["Sutrisno", "Wagiyem", "Budi", "Sari"];
    assert_eq!(card(&v, couple).await, as_before);
}

/// Whoever comes, in whichever way, takes no place of the last ones on the card
/// who went.
#[sqlx::test]
async fn nobody_takes_the_place_of_who_may_return(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let mut siti = v.birth("2026-11-05").await;
    siti["child"]["name"] = "Siti".into();
    let siti = v.record("births", &siti).await;
    let siti = &siti["people"][0]["id"];
    let going = [(&v.couple["members"][2]["id"], "head"), (siti, "relative")];
    let rt = v.h.rt(1, 1).await;
    for (kind, name) in [
        ("births", "Sari"),
        ("arrivals", "Tuti"),
        ("regroups", "Kartini"),
    ] {
        let form = founding(&v, &[couple], &going, rt, "2026-11-10").await;
        let gone = v.record("regroups", &form).await;
        let form = match kind {
            "births" => v.birth("2026-11-12").await,
            "arrivals" => {
                let tuti = json!([person("Tuti", "relative")]);
                v.joining("2026-11-12", tuti).await
            }
            _ => {
                let kartini = [(&v.alone["members"][0]["id"], "relative")];
                into_family(&v, couple, &[&v.alone["id"]], &kartini, "2026-11-12").await
            }
        };
        let entry = v.record(kind, &form).await;
        v.voided(&gone).await;
        let expected = ["Sutrisno", "Wagiyem", "Budi", "Siti", name];
        assert_eq!(card(&v, couple).await, expected);
        v.voided(&entry).await;
        assert_eq!(card(&v, couple).await, expected[..4]);
    }
}

/// Whoever returns is before the one who has their number by now, and those who
/// stayed are in the order they had. No change gives a number twice, so SQL does.
#[sqlx::test]
async fn a_place_that_someone_else_has(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let wagiyem = &v.couple["members"][1]["id"];
    v.record("births", &v.birth("2026-11-05").await).await;
    let gone = joins_kartini(&v, wagiyem, "2026-11-10").await;
    v.run("UPDATE residents SET position = 2 WHERE name = 'Budi'")
        .await;
    v.run("UPDATE residents SET position = 3 WHERE name = 'Sari'")
        .await;
    v.run("DELETE FROM audit_entries").await;
    v.voided(&gone).await;
    let as_before = ["Sutrisno", "Wagiyem", "Budi", "Sari"];
    assert_eq!(card(&v, couple).await, as_before);
    // The void is none of theirs who only made room.
    let told: Vec<Vec<Uuid>> =
        sqlx::query_scalar("SELECT resident_ids FROM audit_entries ORDER BY id")
            .fetch_all(&v.h.pool)
            .await
            .unwrap();
    assert_eq!(told, [[uuid(wagiyem)], [uuid(wagiyem)]]);

    // Two in one place are in the order that the next correction gives them.
    v.run("UPDATE residents SET position = 2 WHERE name = 'Budi'")
        .await;
    corrected(&v, couple, |form| {
        form["members"].as_array_mut().unwrap().reverse();
    })
    .await;
    let reversed = ["Sari", "Budi", "Wagiyem", "Sutrisno"];
    assert_eq!(card(&v, couple).await, reversed);
}

/// Those who stay are put in another order meanwhile. It holds, and whoever
/// returns is the second and the third again.
#[sqlx::test]
async fn a_card_in_another_order(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [wagiyem, budi] = [1, 2].map(|n| &v.couple["members"][n]["id"]);
    v.record("births", &v.birth("2026-11-05").await).await;
    let one = joins_kartini(&v, wagiyem, "2026-11-10").await;
    let two = joins_kartini(&v, budi, "2026-11-11").await;
    corrected(&v, couple, |form| {
        form["members"].as_array_mut().unwrap().reverse();
    })
    .await;
    assert_eq!(card(&v, couple).await, ["Sari", "Sutrisno"]);
    let tuti = json!([person("Tuti", "relative")]);
    v.record("arrivals", &v.joining("2026-11-12", tuti).await)
        .await;
    v.voided(&two).await;
    let with_budi = ["Sari", "Budi", "Sutrisno", "Tuti"];
    assert_eq!(card(&v, couple).await, with_budi);
    v.voided(&one).await;
    let with_both = ["Sari", "Wagiyem", "Budi", "Sutrisno", "Tuti"];
    assert_eq!(card(&v, couple).await, with_both);
}

#[sqlx::test]
async fn nobody_returns_to_a_closed_rt(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2026-11-10").await;
    let moved = v.record("moves", &form).await;
    let gone = v
        .record("departures", &v.departure(&v.alone, "2026-11-10").await)
        .await;
    v.run("UPDATE region_units SET is_active = false WHERE level = 'rt'")
        .await;
    let before = everyone(&v).await;
    for change in [&moved, &gone] {
        let reply = v.void(change, json!({"reason": "Salah catat"})).await;
        assert_error(&reply, "rt_id", "rt_inactive");
    }
    assert_eq!(everyone(&v).await, before);
    v.run("UPDATE region_units SET is_active = true").await;
    // An RT that nobody returns to may stay closed: the emptied Family goes back
    // to it without anyone.
    let all = v
        .record("departures", &v.departure(&v.couple, "2026-11-11").await)
        .await;
    let mut again = v.arrival(2, "2026-11-12").await;
    again["family"]["new"]["card_number"] = CARD.into();
    let again = v.record("arrivals", &again).await;
    v.run(
        "UPDATE region_units SET is_active = false WHERE level = 'rt' AND parent_id =
             (SELECT id FROM region_units WHERE level = 'rw' AND number = 2)",
    )
    .await;
    v.voided(&again).await;
    let reply = v.void(&all, json!({"reason": "Salah catat"})).await;
    assert_error(&reply, "rt_id", "rt_inactive");
}

/// With whoever returns, the Family has to fit on the form, as with whoever
/// enters it. Who left the Village is on its card too.
#[sqlx::test]
async fn nobody_returns_to_a_full_card(pool: PgPool) {
    let v = Village::new(pool).await;
    let [wagiyem, budi] = [1, 2].map(|n| &v.couple["members"][n]["id"]);
    let come = async |many: usize| {
        let people = vec![person("Tuti", "relative"); many];
        let form = v.joining("2026-11-12", json!(people)).await;
        v.record("arrivals", &form).await;
    };
    let gone = joins_kartini(&v, budi, "2026-11-10").await;
    come(37).await;
    v.voided(&gone).await;
    assert_eq!(v.members(&v.couple["id"]).await.len(), 40);

    let gone = joins_kartini(&v, budi, "2026-11-10").await;
    come(1).await;
    let left = leaves(&v, wagiyem, "2026-11-13").await;
    v.record("departures", &left).await;
    let form = return_of_wagiyem(&v, "2026-11-14").await;
    let returned = v.record("arrivals", &form).await;
    come(1).await;
    let before = everyone(&v).await;
    for change in [&gone, &returned] {
        let reply = v.void(change, json!({"reason": "Salah catat"})).await;
        assert_error(&reply, "members", "too_many_items");
    }
    assert_eq!(everyone(&v).await, before);
}

/// Nobody lives in a Family that a voided change created, so it keeps no address,
/// also none that was corrected since.
#[sqlx::test]
async fn a_family_that_never_was_has_no_address(pool: PgPool) {
    let v = Village::new(pool).await;
    for correction in [None, Some("Jl. Kenanga 3")] {
        let mut form = v.arrival(2, "2026-11-20").await;
        form["family"]["new"]["address"] = "Jl. Kenanga 2".into();
        let arrival = v.record("arrivals", &form).await;
        let family = &form["family"]["new"]["id"];
        if let Some(address) = correction {
            corrected(&v, family, |form| form["address"] = address.into()).await;
        }
        v.voided(&arrival).await;
        assert_eq!(v.family(family).await["address"], Value::Null);
    }
}

#[sqlx::test]
async fn an_address_that_was_corrected_stays(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let rt = v.h.rt(1, 1).await;
    let mut form = moving(&v, &[couple], rt, "2026-11-10").await;
    form["address"] = "Jl. Kenanga 2".into();
    let moved = v.record("moves", &form).await;
    corrected(&v, couple, |form| form["address"] = "Jl. Kenanga 3".into()).await;
    v.voided(&moved).await;
    let family = v.family(couple).await;
    assert_eq!(family["address"], "Jl. Kenanga 3");
    assert_eq!(family["place"], v.couple["place"]);
    // One that the move did not write, although it is what was there before.
    let form = moving(&v, &[couple], rt, "2026-11-10").await;
    let moved = v.record("moves", &form).await;
    corrected(&v, couple, |form| form["address"] = Value::Null).await;
    v.voided(&moved).await;
    assert_eq!(v.family(couple).await["address"], Value::Null);
}

/// The void of a return puts back what the return wrote over, also what was
/// corrected since, and keeps the NIK.
#[sqlx::test]
async fn a_return_that_was_someone_else(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let (couple, wagiyem) = (
        &v.couple["id"].clone(),
        &v.couple["members"][1]["id"].clone(),
    );
    v.run(
        "UPDATE residents SET citizenship = 'wna', citizenship_corrected_on = '2026-11-05'
         WHERE name = 'Wagiyem'",
    )
    .await;
    let gone = v
        .record("departures", &leaves(&v, wagiyem, "2026-11-10").await)
        .await;
    let before = everyone(&v).await;
    let mut form = return_of_wagiyem(&v, "2026-11-12").await;
    let returned = &mut form["family"]["new"]["members"][0];
    returned["sex"] = "male".into();
    returned["citizenship"] = "wni".into();
    let returned = v.record("arrivals", &form).await;
    let id = &form["family"]["new"]["id"];
    v.later(datetime!(2026-12-10 03:00 UTC)).await;
    corrected(&v, id, |form| {
        form["members"][0]["name"] = "Wagiyah".into();
        form["members"][0]["citizenship"] = "wna".into();
        // The return left this as it was.
        form["members"][0]["father_name"] = "Karto".into();
    })
    .await;
    // Counted under what the return says, which nobody dated before.
    v.store_month().await;
    v.voided(&returned).await;
    let mut expected = before.clone();
    for resident in expected.0.as_array_mut().unwrap() {
        if resident["id"] == *wagiyem {
            // Her father was never stored with the return.
            resident["father_name"] = "Karto".into();
        }
    }
    assert_eq!(everyone(&v).await, expected);
    assert_eq!(v.members(couple).await[1], line("Wagiyem", "left", "wife"));
    let reply =
        v.h.get(
            &format!("{RESIDENTS}/{}", wagiyem.as_str().unwrap()),
            &v.admin,
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["resident"]["state"], "left");
    assert!(reply.body["resident"]["nik_masked"].is_string());
    assert_eq!(reply.body["resident"]["nik_mismatch"], false);
    // She can still return, and her Departure can go.
    let reply = v.void(&gone, json!({"reason": "Salah catat"})).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    v.agrees().await;
}

/// November is stored while a return in December says that Wagiyem is a
/// foreigner, so her return in November counts as one. The void of the one in
/// December takes that back, and December counts the difference.
#[sqlx::test]
async fn a_return_that_an_earlier_month_was_stored_with(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let wagiyem = &v.couple["members"][1]["id"].clone();
    v.record("departures", &leaves(&v, wagiyem, "2026-11-05").await)
        .await;
    let mut home = return_of_wagiyem(&v, "2026-11-08").await;
    home["family"]["new"]["members"][0]["citizenship"] = "wni".into();
    v.record("arrivals", &home).await;
    v.later(datetime!(2026-12-15 03:00 UTC)).await;
    let family = v.family(&home["family"]["new"]["id"]).await;
    let mut form = v.departure(&family, "2026-12-05").await;
    form["residents"] = json!([wagiyem]);
    let others = json!([]);
    form["new_head"] = heads(&v, &family["id"], &family["members"][1]["id"], others).await;
    let gone = v.record("departures", &form).await;
    let mut form = return_of_wagiyem(&v, "2026-12-10").await;
    form["family"]["new"]["card_number"] = "9999990101200003".into();
    form["family"]["new"]["members"]
        .as_array_mut()
        .unwrap()
        .pop();
    let returned = v.record("arrivals", &form).await;
    v.store_month().await;
    v.voided(&returned).await;
    v.voided(&gone).await;
    let december = row("2026-12 Mawar", [4, 0, 1, 0, 1, 4]);
    assert_eq!(v.rows().await[0], december);
}

/// The recap cannot tell a correction that forgot its date from such a void, but
/// the harness can.
#[sqlx::test]
async fn the_harness_finds_a_correction_without_a_date(pool: PgPool) {
    let v = Village::new(pool).await;
    let wagiyem = uuid(&v.couple["members"][1]["id"]);
    v.run("UPDATE residents SET sex = 'male' WHERE name = 'Wagiyem'")
        .await;
    assert_eq!(v.undated().await, [(wagiyem, "sex".to_owned())]);
    v.run("UPDATE residents SET sex_corrected_on = '2026-11-20' WHERE name = 'Wagiyem'")
        .await;
    v.agrees().await;
}

/// Everything that may answer with people, as text.
async fn answers(v: &Village, family: &Value) -> String {
    let mut answers = String::new();
    let id = family.as_str().unwrap();
    for body in [
        json!({"filter": {"text": "Tini"}}),
        json!({"filter": {"state": "left"}}),
        json!({"filter": {"state": "died"}}),
        json!({"filter": {"state": "active"}}),
        json!({"filter": {"state": "left", "nik": "missing"}}),
        json!({"filter": {"text": NEW_CARD, "state": "left"}}),
        json!({"filter": {"text": NEWCOMER, "state": "left"}}),
    ] {
        let reply =
            v.h.post(&format!("{RESIDENTS}/search"), &v.admin, body)
                .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        answers += &reply.body.to_string();
    }
    let lists = json!({"filter": {"state": "left"}, "with_numbers": true});
    let print =
        v.h.post(&format!("{RESIDENTS}/print"), &v.admin, lists)
            .await;
    if print.status == StatusCode::OK {
        answers += &common::pdf_text(&print.bytes).join("\n");
    }
    for text in ["Tini", "Sari", NEWCOMER, NEW_CARD] {
        let body = json!({"filter": {"text": text}});
        let reply =
            v.h.post(&format!("{FAMILIES}/search"), &v.admin, body)
                .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        answers += &reply.body.to_string();
    }
    for body in [
        json!({"nik": NEWCOMER, "card_number": NEW_CARD}),
        json!({"name": "Tini", "birth_date": "1990-08-17"}),
        json!({"name": "Sari", "birth_date": "2026-11-20"}),
    ] {
        let reply =
            v.h.post(&format!("{RESIDENTS}/lookup"), &v.admin, body)
                .await;
        assert_eq!(reply.body, json!({"matches": []}));
    }
    for family in [id, v.couple["id"].as_str().unwrap()] {
        let detail = v.h.get(&format!("{FAMILIES}/{family}"), &v.admin).await;
        assert_eq!(detail.status, StatusCode::OK, "{}", detail.body);
        answers += &detail.body.to_string();
        answers += &v.h.form(&v.admin, &json!(family)).await.to_string();
    }
    for rt in 1..=3 {
        let rt = v.h.rt(1, rt).await;
        let path = format!("/api/admin/population/rts/{rt}");
        let rows = v.h.get(&format!("{path}/families"), &v.admin).await;
        assert_eq!(rows.status, StatusCode::OK, "{}", rows.body);
        answers += &rows.body.to_string();
        let paper = json!({"paper": "f4"});
        let paper =
            v.h.post(&format!("{path}/check-list"), &v.admin, paper)
                .await;
        if paper.status == StatusCode::OK {
            answers += &common::pdf_text(&paper.bytes).join("\n");
        }
    }
    answers
}

#[sqlx::test]
async fn who_never_was_here_shows_nowhere(pool: PgPool) {
    let v = Village::new(pool).await;
    let progress = "/api/admin/population/progress";
    let counts = v.h.get(progress, &v.admin).await.body;
    let mut sari = v.birth("2026-11-20").await;
    // It says a day later than the birth.
    sari["child"]["nik"] = "9999996111260001".into();
    let birth = v.record("births", &sari).await;
    let mut form = v.arrival(2, "2026-11-20").await;
    form["family"]["new"]["card_number"] = NEW_CARD.into();
    form["family"]["new"]["members"][0]["nik"] = NEWCOMER.into();
    let arrival = v.record("arrivals", &form).await;
    let family = &form["family"]["new"]["id"];
    let [sari, tini] = [&birth, &arrival].map(|change| change["people"][0]["id"].clone());
    let shown = async |resident: &Value| {
        let path = format!("{RESIDENTS}/{}", resident.as_str().unwrap());
        let detail = v.h.get(&path, &v.admin).await;
        let reveal =
            v.h.post(&format!("{path}/reveal"), &v.admin, json!({}))
                .await;
        let print = json!({"paper": "f4"});
        let print = v.h.post(&format!("{path}/print"), &v.admin, print).await;
        [detail, reveal, print]
    };
    for reply in shown(&tini).await {
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    let death = v.death(&v.couple, 3, "2026-11-20").await;
    v.voided(&birth).await;
    let voided = v.voided(&arrival).await;
    let stored: Vec<(String, String, bool, Option<String>, bool)> = sqlx::query_as(
        "SELECT name, state, entry_voided, nik, nik_mismatch FROM residents
         WHERE id = ANY($1) ORDER BY name",
    )
    .bind(vec![uuid(&sari), uuid(&tini)])
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let gone = |name: &str| (name.to_owned(), "left".to_owned(), true, None, false);
    assert_eq!(stored, [gone("Sari"), gone("Tini")]);
    let answers = answers(&v, family).await;
    for hidden in ["Tini", "Sari", NEWCOMER, NEW_CARD] {
        assert!(!answers.contains(hidden), "{hidden} in {answers}");
    }
    for resident in [&sari, &tini] {
        for reply in shown(resident).await {
            assert_problem(&reply, StatusCode::NOT_FOUND, "resident_not_found");
        }
    }
    let reply = v.send("deaths", &death).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "resident_not_found");
    assert_eq!(v.h.get(progress, &v.admin).await.body, counts);

    // Nor is she among those whose number a search confirms.
    let reader = v.h.session(&[Permission::ResidentRead]).await;
    let find = json!({"filter": {"text": CARD}});
    v.h.post(&format!("{FAMILIES}/search"), &reader, find).await;
    let confirmed: Vec<Uuid> = sqlx::query_scalar(
        "SELECT resident_ids FROM audit_entries
         WHERE summary = 'Matched the number of a family in a search'",
    )
    .fetch_one(&v.h.pool)
    .await
    .unwrap();
    assert_eq!(
        confirmed,
        [0, 1, 2].map(|n| uuid(&v.couple["members"][n]["id"]))
    );

    // Only the change still tells of them.
    let person = &voided["people"][0];
    assert_eq!((&person["id"], &person["name"]), (&tini, &json!("Tini")));
    assert_eq!(person["entry_voided"], true);
    let find = json!({"filter": {"resident_id": tini}});
    let found = v.h.post(&format!("{CHANGES}/search"), &v.admin, find).await;
    assert_eq!(found.body["changes"], json!([voided]));

    // The numbers are free for whom they belong to.
    let mut right = v.arrival(2, "2026-11-20").await;
    right["family"]["new"]["card_number"] = NEW_CARD.into();
    right["family"]["new"]["members"] = json!([person_with(NEWCOMER)]);
    v.record("arrivals", &right).await;
    // A correction of the Family she was in says nothing of the child, and may
    // not name her.
    corrected(&v, &v.couple["id"], |form| {
        form["address"] = "Jl. Melati 8".into();
    })
    .await;
    let mut form = v.h.form(&v.admin, &v.couple["id"]).await;
    let mut again = form["members"][2].clone();
    again["id"] = sari.clone();
    form["members"].as_array_mut().unwrap().push(again);
    let path = format!("{FAMILIES}/{}", v.couple["id"].as_str().unwrap());
    let reply = v.h.put(&path, &v.admin, form).await;
    assert_problem(&reply, StatusCode::CONFLICT, "members_fixed");
}

fn person_with(nik: &str) -> Value {
    let mut person = person("Ratih", "head");
    person["nik"] = nik.into();
    person
}

/// A voided change binds no date any more.
#[sqlx::test]
async fn it_happened_on_another_day(pool: PgPool) {
    let v = Village::new(pool).await;
    let budi = &v.couple["members"][2]["id"];
    let gone = v
        .record("departures", &leaves(&v, budi, "2026-11-20").await)
        .await;
    let mut back = person("Budi", "child");
    back["nik"] = NEWCOMER.into();
    v.run("UPDATE residents SET nik = '9999995708900003' WHERE name = 'Budi'")
        .await;
    let mut form = v.joining("2026-11-19", json!([back])).await;
    form["returning"] = json!([budi]);
    assert_too_early(&v.send("arrivals", &form).await, &gone);
    v.voided(&gone).await;
    v.record("departures", &leaves(&v, budi, "2026-11-18").await)
        .await;
    form["header"] = header("2026-11-19");
    form["family"]["join"]["updated_at"] = as_read(&v, &v.couple["id"]).await["updated_at"].clone();
    v.record("arrivals", &form).await;
}

#[sqlx::test]
async fn two_void_the_same_change_at_once(pool: PgPool) {
    let v = Village::new(pool).await;
    let change = v
        .record("deaths", &death_of_the_head(&v, "2026-11-20").await)
        .await;
    let reason = || json!({"reason": "Salah catat"});
    let (one, two) = tokio::join!(v.void(&change, reason()), v.void(&change, reason()));
    let (done, refused) = if one.status == StatusCode::OK {
        (one, two)
    } else {
        (two, one)
    };
    assert_eq!(done.status, StatusCode::OK, "{}", done.body);
    assert_problem(&refused, StatusCode::CONFLICT, "already_voided");
    v.agrees().await;
}

/// A void against a change that relies on what it takes back.
#[sqlx::test]
async fn a_void_and_a_later_change_at_once(pool: PgPool) {
    let v = Village::new(pool).await;
    let birth = v.record("births", &v.birth("2026-11-10").await).await;
    let death = v.death(&v.couple, 3, "2026-11-20").await;
    let reason = json!({"reason": "Salah catat"});
    let (void, death) = tokio::join!(v.void(&birth, reason), v.send("deaths", &death));
    if void.status == StatusCode::OK {
        assert_problem(&death, StatusCode::NOT_FOUND, "resident_not_found");
    } else {
        assert_eq!(death.status, StatusCode::CREATED, "{}", death.body);
        assert_newer(&void, &death.body);
    }
    v.agrees().await;
}

#[sqlx::test]
async fn a_void_that_cannot_be(pool: PgPool) {
    let v = Village::new(pool).await;
    let birth = v.record("births", &v.birth("2026-11-20").await).await;
    let before = everyone(&v).await;
    for (reason, code) in [
        ("  ".to_owned(), "required"),
        ("a".repeat(501), "text_too_long"),
        (format!("NIK {SUTRISNO} keliru"), "number_in_text"),
    ] {
        let reply = v.void(&birth, json!({"reason": reason})).await;
        assert_error(&reply, "reason", code);
    }
    let nobody = json!({"id": Uuid::new_v4()});
    let reply = v.void(&nobody, json!({"reason": "Keliru"})).await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "change_not_found");
    let reply =
        v.h.post(
            &format!("{CHANGES}/x/void"),
            &v.admin,
            json!({"reason": "Keliru"}),
        )
        .await;
    assert_problem(&reply, StatusCode::NOT_FOUND, "change_not_found");
    assert_eq!(everyone(&v).await, before);
    // As long as it may be.
    let reason = "a".repeat(500);
    let reply = v.void(&birth, json!({"reason": reason})).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[sqlx::test]
async fn a_void_leaves_a_trace_without_a_name(pool: PgPool) {
    let v = Village::new(pool).await;
    let wagiyem = uuid(&v.couple["members"][1]["id"]);
    let mut form = v.arrival(2, "2026-11-20").await;
    form["family"]["new"]["card_number"] = NEW_CARD.into();
    form["family"]["new"]["members"][0]["nik"] = NEWCOMER.into();
    let arrival = v.record("arrivals", &form).await;
    let death = v
        .record("deaths", &death_of_the_head(&v, "2026-11-20").await)
        .await;
    let form = moving(&v, &[&v.alone["id"]], v.h.rt(1, 1).await, "2026-11-20").await;
    let moved = v.record("moves", &form).await;
    let logs = common::capture_logs();
    v.run("DELETE FROM audit_entries").await;
    let reason = json!({"reason": "Keliru, itu Paijo"});
    for change in [&arrival, &death, &moved] {
        let reply = v.void(change, reason.clone()).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    let entries: Vec<(String, String, String, String, Value, Vec<Uuid>)> = sqlx::query_as(
        "SELECT action, object_type, object_id, summary, changes, resident_ids
         FROM audit_entries ORDER BY id",
    )
    .fetch_all(&v.h.pool)
    .await
    .unwrap();
    let entry = |object: &str, id: &str, summary: &str, changes: Value, resident: Uuid| {
        let [action, object, id, summary] = ["update", object, id, summary].map(str::to_owned);
        (action, object, id, summary, changes, vec![resident])
    };
    let voided = |change: &Value, summary: &str, resident: Uuid| {
        let id = change["id"].as_str().unwrap();
        entry("population_change", id, summary, json!([]), resident)
    };
    let tini = uuid(&arrival["people"][0]["id"]);
    let family = arrival["families"][0]["family"]["id"].as_str().unwrap();
    let number = |field: &str| json!([{"field": field, "sensitive": true}]);
    let relationship = |before: &str, after: &str| {
        json!([{
            "field": "relationship", "before": before, "after": after, "sensitive": true,
        }])
    };
    let budi = uuid(&v.couple["members"][2]["id"]);
    let updated = |changes: Value, resident: Uuid| {
        entry(
            "resident",
            &resident.to_string(),
            "Updated resident",
            changes,
            resident,
        )
    };
    assert_eq!(
        entries,
        [
            voided(&arrival, "Voided an arrival", tini),
            entry(
                "family",
                family,
                "Updated family",
                number("card_number"),
                tini
            ),
            updated(number("nik"), tini),
            voided(
                &death,
                "Voided a death",
                uuid(&v.couple["members"][0]["id"])
            ),
            updated(relationship("head", "wife"), wagiyem),
            updated(relationship("relative", "child"), budi),
            voided(
                &moved,
                "Voided an internal move",
                uuid(&v.alone["members"][0]["id"])
            ),
        ]
    );
    let output = logs.text();
    for secret in ["Paijo", "Tini", "Sutrisno", NEWCOMER, NEW_CARD, WAGIYEM] {
        assert!(!output.contains(secret), "{secret}");
    }
    // Nor does the print that someone asks for about themselves (D-94) tell why.
    let path = format!("{RESIDENTS}/{wagiyem}/print");
    let print = v.h.post(&path, &v.admin, json!({"paper": "f4"})).await;
    assert_eq!(print.status, StatusCode::OK, "{}", print.body);
    let text = common::pdf_text(&print.bytes).join("\n");
    assert!(
        !text.contains("Paijo") && !text.contains("Tindakan lain"),
        "{text}"
    );
}

/// Whom the entries with this summary carry, the newest first.
async fn carried(v: &Village, summary: &str) -> Vec<Vec<Uuid>> {
    let sql = "SELECT resident_ids FROM audit_entries WHERE summary = $1 ORDER BY id DESC";
    let carried = sqlx::query_scalar(sql).bind(summary);
    carried.fetch_all(&v.h.pool).await.unwrap()
}

/// Whether the print of someone's own data (D-94) tells of `what`.
async fn history_tells(v: &Village, resident: &Value, what: &str) -> bool {
    let path = format!("{RESIDENTS}/{}/print", resident.as_str().unwrap());
    let print = v.h.post(&path, &v.admin, json!({"paper": "f4"})).await;
    assert_eq!(print.status, StatusCode::OK, "{}", print.body);
    common::pdf_text(&print.bytes).join(" ").contains(what)
}

/// The void of a death is in nobody's history for whom it changed nothing: what
/// they are was corrected since, or the answer says what they are already.
#[sqlx::test]
async fn a_void_is_told_to_those_it_concerns(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let voided = "Dibatalkan: Kematian";
    let death = v
        .record("deaths", &death_of_the_head(&v, "2026-11-20").await)
        .await;
    corrected(&v, couple, |form| {
        form["members"][2]["relationship"] = "other".into();
    })
    .await;
    v.voided(&death).await;
    assert_eq!(carried(&v, "Voided a death").await, [[uuid(sutrisno)]]);
    assert!(!history_tells(&v, budi, voided).await);

    corrected(&v, couple, |form| {
        form["members"][2]["relationship"] = "child".into();
    })
    .await;
    let death = v
        .record("deaths", &death_of_the_head(&v, "2026-11-20").await)
        .await;
    corrected(&v, couple, |form| {
        form["members"][1]["relationship"] = "parent".into();
        form["members"][2]["relationship"] = "head".into();
    })
    .await;
    let given = [(sutrisno, "head"), (wagiyem, "parent"), (budi, "child")];
    let reply = void_with(&v, &death, &given).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let told = carried(&v, "Voided a death").await;
    assert_eq!(told, [[uuid(sutrisno)], [uuid(sutrisno)]]);
    assert!(!history_tells(&v, wagiyem, voided).await);
    assert!(history_tells(&v, sutrisno, voided).await);
}

/// Whoever lives in a Family that the void takes to another RT goes along, and
/// nobody else on its card does.
#[sqlx::test]
async fn the_void_of_a_move_is_told_to_who_goes_along(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let [sutrisno, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    v.record("departures", &leaves(&v, budi, "2026-11-10").await)
        .await;
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2026-11-20").await;
    let moved = v.record("moves", &form).await;
    v.voided(&moved).await;
    let mut told = carried(&v, "Voided an internal move").await;
    let mut expected = [uuid(sutrisno), uuid(wagiyem)];
    told[0].sort_unstable();
    expected.sort_unstable();
    assert_eq!(told, [expected]);
    assert!(!history_tells(&v, budi, "Dibatalkan: Pindah RT").await);
}

/// A voided change is kept like any other (D-92).
#[sqlx::test]
async fn a_voided_change_is_never_deleted(pool: PgPool) {
    let v = Village::new(pool.clone()).await;
    let birth = v.record("births", &v.birth("2026-11-20").await).await;
    v.voided(&birth).await;
    for table in [
        "population_change_residents",
        "population_changes",
        "residents",
    ] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE pranata_app")
            .execute(&mut *tx)
            .await
            .unwrap();
        let statement = format!("DELETE FROM {table}");
        let refused = sqlx::query(sqlx::AssertSqlSafe(statement.as_str()))
            .execute(&mut *tx)
            .await;
        assert!(refused.is_err(), "{statement}");
    }
}

/// The dated changes that the data of `resident` tells of: kind, day, place and
/// whether it was voided.
async fn events_of(v: &Village, resident: &Value) -> Vec<(String, String, String, bool)> {
    let path = format!("{RESIDENTS}/{}", resident.as_str().unwrap());
    let reply = v.h.get(&path, &v.admin).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let text = |event: &Value, field: &str| event[field].as_str().unwrap_or_default().to_owned();
    let events = reply.body["events"].as_array().unwrap().iter();
    events
        .map(|event| {
            let [kind, day, place] = ["kind", "happened_on", "place"].map(|one| text(event, one));
            (kind, day, place, event["voided"] == true)
        })
        .collect()
}

fn told(kind: &str, on: &str, place: &str, voided: bool) -> (String, String, String, bool) {
    (kind.to_owned(), on.to_owned(), place.to_owned(), voided)
}

const MAWAR_1: &str = "Dusun Mawar, RW 001, RT 001";
const MAWAR_3: &str = "Dusun Mawar, RW 001, RT 003";
const MELATI: &str = "Dusun Melati, RW 002, RT 001";

/// Whoever was never in the Family, as it turned out, did not go along with it.
#[sqlx::test]
async fn a_move_is_not_told_to_whose_entry_was_voided(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let [_, wagiyem, budi] = [0, 1, 2].map(|n| &v.couple["members"][n]["id"]);
    let form = into_family(&v, alone, &[couple], &[(budi, "relative")], "2026-11-10").await;
    let joined = v.record("regroups", &form).await;
    let form = moving(&v, &[alone], v.h.rt(1, 1).await, "2026-11-12").await;
    v.record("moves", &form).await;
    v.voided(&joined).await;
    assert_eq!(
        events_of(&v, budi).await,
        [told("regroup", "2026-11-10", MELATI, true)]
    );

    // The same for a return of someone who had left.
    let form = leaves(&v, wagiyem, "2026-11-13").await;
    v.record("departures", &form).await;
    let mut back = person("Wagiyem", "wife");
    back["nik"] = WAGIYEM.into();
    let mut form = v.joining("2026-11-14", json!([back])).await;
    form["returning"] = json!([wagiyem]);
    let returned = v.record("arrivals", &form).await;
    let form = moving(&v, &[couple], v.h.rt(1, 1).await, "2026-11-16").await;
    v.record("moves", &form).await;
    v.voided(&returned).await;
    assert_eq!(
        events_of(&v, wagiyem).await,
        [
            told("departure", "2026-11-13", "Pekanbaru", false),
            told("arrival", "2026-11-14", "Dumai", true),
        ]
    );
}

/// Whoever never left, as it turned out, went along.
#[sqlx::test]
async fn a_move_is_told_to_whose_departure_was_voided(pool: PgPool) {
    let v = Village::new(pool).await;
    let couple = &v.couple["id"];
    let budi = &v.couple["members"][2]["id"];
    let gone = leaves(&v, budi, "2026-11-10").await;
    let gone = v.record("departures", &gone).await;
    let form = moving(&v, &[couple], v.h.rt(2, 1).await, "2026-11-12").await;
    v.record("moves", &form).await;
    v.voided(&gone).await;
    assert_eq!(
        events_of(&v, budi).await,
        [
            told("departure", "2026-11-10", "Pekanbaru", true),
            told("move", "2026-11-12", MELATI, false),
        ]
    );
}

/// Who was in the Family on the day it moved went along, whatever was recorded
/// first.
#[sqlx::test]
async fn a_move_is_told_by_its_date(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let budi = &v.couple["members"][2]["id"];
    let form = moving(&v, &[couple], v.h.rt(1, 1).await, "2026-11-20").await;
    v.record("moves", &form).await;
    let birth = v.record("births", &v.birth("2026-11-10").await).await;
    assert_eq!(
        events_of(&v, &birth["people"][0]["id"]).await,
        [
            told("birth", "2026-11-10", MAWAR_3, false),
            told("move", "2026-11-20", MAWAR_1, false),
        ]
    );
    let form = into_family(&v, alone, &[couple], &[(budi, "relative")], "2026-11-12").await;
    v.record("regroups", &form).await;
    assert_eq!(
        events_of(&v, budi).await,
        [told("regroup", "2026-11-12", MELATI, false)]
    );
    // They came to where it had moved to by then.
    let form = moving(&v, &[alone], v.h.rt(1, 2).await, "2026-11-08").await;
    v.record("moves", &form).await;
    assert_eq!(
        events_of(&v, budi).await,
        [told(
            "regroup",
            "2026-11-12",
            "Dusun Mawar, RW 001, RT 002",
            false
        )]
    );
}

/// A voided event keeps the place it had, also when the move that had brought
/// the Family there is voided after it.
#[sqlx::test]
async fn a_voided_event_keeps_its_place(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let budi = &v.couple["members"][2]["id"];
    let form = moving(&v, &[alone], v.h.rt(1, 1).await, "2026-11-08").await;
    let moved = v.record("moves", &form).await;
    let form = into_family(&v, alone, &[couple], &[(budi, "relative")], "2026-11-10").await;
    let joined = v.record("regroups", &form).await;
    v.voided(&joined).await;
    v.voided(&moved).await;
    assert_eq!(
        events_of(&v, budi).await,
        [told("regroup", "2026-11-10", MAWAR_1, true)]
    );
}

/// A voided move is told to those it was recorded with, and not to who came
/// later, on whatever day.
#[sqlx::test]
async fn a_voided_move_is_told_to_who_was_there(pool: PgPool) {
    let v = Village::new(pool).await;
    let (couple, alone) = (&v.couple["id"], &v.alone["id"]);
    let budi = &v.couple["members"][2]["id"];
    for family in [couple, alone] {
        let form = moving(&v, &[family], v.h.rt(1, 1).await, "2026-11-20").await;
        let moved = v.record("moves", &form).await;
        v.voided(&moved).await;
    }
    let form = into_family(&v, alone, &[couple], &[(budi, "relative")], "2026-11-10").await;
    v.record("regroups", &form).await;
    assert_eq!(
        events_of(&v, budi).await,
        [
            told("regroup", "2026-11-10", MELATI, false),
            told("move", "2026-11-20", MAWAR_1, true),
        ]
    );
}
