//! Random months of a small Village, played through the API (D-91): every kind of
//! change, corrections and voids, and months that are closed, reopened and sent.
//! After each step every month since the Baseline must agree with what is
//! recorded, a stored month must be as it was stored, what was refused must have
//! changed nothing, and everyone's events must lead to where they live.
//!
//! A failure names the seed of the runner that found it. To play the cases of that
//! runner again, and no others:
//!
//! ```text
//! PROPTEST_RNG_SEED=<seed> cargo test -p pranata --test population_recap_random
//! ```
//!
//! If the run that failed had a `PROPTEST_CASES`, give it the same one, because
//! each runner plays its share of them.

mod common;
mod population_harness;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

use axum::http::{Method, StatusCode};
use population_harness::{
    FAMILIES, Harness, Reply,
    locked::{AUDIT_LOG, CHANGES, MONTHS, Village, as_read, header},
};
use proptest::{
    collection::vec,
    prelude::*,
    sample::Index,
    test_runner::{RngSeed, TestError, TestRunner},
};
use serde_json::{Value, json};
use sqlx::{
    Connection, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};
use time::{Date, Duration};
use uuid::Uuid;

const CASES: u32 = 24;
const RESIDENTS: &str = "/api/admin/population/residents";
/// How many cases are played beside each other, to save time.
const RUNNERS: u32 = 3;
const STEPS: usize = 25;
/// RW and RT: two in Mawar, one in Melati.
const RTS: [(i16, i16); 3] = [(1, 1), (1, 3), (2, 1)];
/// What a run must have done, each at least [`AT_LEAST`] times. Otherwise it would
/// pass by being refused.
const REACHED: [&str; 16] = [
    "birth",
    "death",
    "arrival",
    "return",
    "departure",
    "move",
    "regroup",
    "correction",
    "void",
    "late change",
    "counted void",
    "close",
    "reopen",
    "reopen unchanged",
    "send",
    "refused",
];
const AT_LEAST: usize = 3;
/// How often the cases are played at most until that is so. Once is nearly always
/// enough: the rarest of them, a counted void, comes about ten times in 24 cases.
const ROUNDS: u32 = 4;

/// Someone as a form describes them.
#[derive(Debug, Clone, Copy)]
struct Newcomer {
    female: bool,
    foreigner: bool,
}

/// Where people go. An [`Index`] picks among whatever fits at that moment.
#[derive(Debug, Clone, Copy)]
enum Target {
    New {
        rt: usize,
    },
    LivedIn(Index),
    /// A Family that nobody lives in any more.
    Emptied {
        family: Index,
        rt: usize,
    },
}

/// One step. One that nothing fits does nothing. `back` is how many days ago it
/// happened; the API may answer with a later day, which is then taken.
#[derive(Debug, Clone)]
enum Step {
    Wait {
        days: i64,
    },
    Birth {
        family: Index,
        child: Newcomer,
        back: i64,
    },
    Death {
        who: Index,
        back: i64,
    },
    Arrive {
        target: Target,
        members: Vec<Newcomer>,
        /// The first of them is someone who once left.
        returning: Option<Index>,
        back: i64,
    },
    Depart {
        family: Index,
        /// Everyone, or one of them.
        one: Option<Index>,
        back: i64,
    },
    Move {
        families: Vec<Index>,
        rt: usize,
        back: i64,
    },
    Regroup {
        movers: Vec<Index>,
        target: Target,
        back: i64,
    },
    Correct {
        who: Index,
        field: &'static str,
    },
    Void {
        change: Index,
        /// Rather one that a stored month counted.
        counted: bool,
    },
    Close {
        /// And reopen it at once, then close it again.
        twice: bool,
        otherwise: Index,
    },
    Reopen {
        otherwise: Index,
    },
    Send {
        otherwise: Index,
    },
}

fn index() -> impl Strategy<Value = Index> {
    any::<Index>()
}

fn back() -> impl Strategy<Value = i64> {
    0..=60_i64
}

fn newcomer() -> impl Strategy<Value = Newcomer> {
    (any::<bool>(), prop::bool::weighted(0.25))
        .prop_map(|(female, foreigner)| Newcomer { female, foreigner })
}

fn target() -> impl Strategy<Value = Target> {
    let rt = || 0..RTS.len();
    prop_oneof![
        rt().prop_map(|rt| Target::New { rt }),
        index().prop_map(Target::LivedIn),
        (index(), rt()).prop_map(|(family, rt)| Target::Emptied { family, rt }),
    ]
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        // The first is what a failing case shrinks to: waiting no days.
        5 => (0..=40_i64).prop_map(|days| Step::Wait { days }),
        2 => (index(), newcomer(), back())
            .prop_map(|(family, child, back)| Step::Birth { family, child, back }),
        2 => (index(), back()).prop_map(|(who, back)| Step::Death { who, back }),
        4 => (target(), vec(newcomer(), 1..=3), prop::option::weighted(0.8, index()), back()).prop_map(
            |(target, members, returning, back)| Step::Arrive { target, members, returning, back }
        ),
        3 => (index(), prop::option::of(index()), back())
            .prop_map(|(family, one, back)| Step::Depart { family, one, back }),
        3 => (vec(index(), 1..=2), 0..RTS.len(), back())
            .prop_map(|(families, rt, back)| Step::Move { families, rt, back }),
        3 => (vec(index(), 1..=3), target(), back())
            .prop_map(|(movers, target, back)| Step::Regroup { movers, target, back }),
        2 => (index(), prop_oneof![Just("sex"), Just("citizenship")])
            .prop_map(|(who, field)| Step::Correct { who, field }),
        5 => (index(), prop::bool::weighted(0.7))
            .prop_map(|(change, counted)| Step::Void { change, counted }),
        5 => (prop::bool::weighted(0.25), index())
            .prop_map(|(twice, otherwise)| Step::Close { twice, otherwise }),
        2 => index().prop_map(|otherwise| Step::Reopen { otherwise }),
        4 => index().prop_map(|otherwise| Step::Send { otherwise }),
    ]
}

/// Someone who was ever recorded and not voided away.
#[derive(Debug, Clone, sqlx::FromRow)]
struct Person {
    id: Uuid,
    /// Of its own, so that people have an order that each run repeats.
    name: String,
    nik: Option<String>,
    family_id: Uuid,
    state: String,
    relationship: String,
}

impl Person {
    fn is_there(&self) -> bool {
        self.state == "active"
    }
}

/// How often each thing was done.
type Tally = BTreeMap<&'static str, usize>;

/// What is counted for a month that was closed and not touched since.
struct Untouched {
    month: String,
    /// `getMonth` and every table before it was closed.
    before: (Value, BTreeMap<String, String>),
    /// Every table right after it.
    after: BTreeMap<String, String>,
}

struct Play {
    v: Village,
    /// What each month that is stored now held when it was closed.
    stored: BTreeMap<Date, String>,
    untouched: Option<Untouched>,
    /// Of the names and numbers given so far.
    given: u32,
    tally: Tally,
}

fn pick<T: Clone>(from: &[T], index: Index) -> Option<T> {
    (!from.is_empty()).then(|| index.get(from).clone())
}

impl Play {
    fn done(&mut self, what: &'static str) {
        *self.tally.entry(what).or_default() += 1;
    }

    fn day(&self, back: i64) -> String {
        (self.v.today() - Duration::days(back)).to_string()
    }

    async fn rt(&self, rt: usize) -> Uuid {
        let (rw, rt) = RTS[rt];
        self.v.h.rt(rw, rt).await
    }

    async fn people(&self) -> Vec<Person> {
        sqlx::query_as(
            "SELECT id, name, nik, family_id, state, relationship
             FROM residents WHERE NOT entry_voided ORDER BY name",
        )
        .fetch_all(&self.v.h.pool)
        .await
        .unwrap()
    }

    /// The Families where someone lives, by who comes first among them.
    async fn lived_in(&self) -> Vec<Uuid> {
        let mut families = Vec::new();
        for person in self.people().await.iter().filter(|one| one.is_there()) {
            if !families.contains(&person.family_id) {
                families.push(person.family_id);
            }
        }
        families
    }

    /// The Families that nobody lives in any more, with their card numbers.
    async fn emptied(&self) -> Vec<(Uuid, String)> {
        sqlx::query_as(
            "SELECT id, card_number FROM families f
             WHERE card_number IS NOT NULL AND NOT EXISTS (
                 SELECT 1 FROM residents WHERE family_id = f.id AND state = 'active')
             ORDER BY card_number",
        )
        .fetch_all(&self.v.h.pool)
        .await
        .unwrap()
    }

    /// 16 digits that nobody has. `kind` keeps people and Families apart.
    fn number(&mut self, kind: &str) -> String {
        self.given += 1;
        format!("999999{kind}{:04}", 1000 + self.given)
    }

    fn describe(&mut self, one: Newcomer, relationship: &str) -> Value {
        let nik = self.number("010190");
        json!({
            "name": format!("Warga {:04}", self.given), "nik": nik,
            "sex": if one.female { "female" } else { "male" },
            "citizenship": if one.foreigner { "wna" } else { "wni" },
            "birth_date": "1990-01-01", "relationship": relationship,
        })
    }

    /// Who heads `family` once `going` are gone; `None` when nobody has to be
    /// asked.
    async fn new_head(&self, family: Uuid, going: &BTreeSet<Uuid>) -> Option<Value> {
        let members = self.people().await;
        let mut members = members
            .iter()
            .filter(|one| one.is_there() && one.family_id == family);
        let head_goes = members
            .clone()
            .any(|one| one.relationship == "head" && going.contains(&one.id));
        let mut staying = members.by_ref().filter(|one| !going.contains(&one.id));
        let head = staying.next().filter(|_| head_goes)?;
        let others: Vec<Value> = staying
            .map(|one| json!({"resident": one.id, "relationship": "relative"}))
            .collect();
        let mut new_head = as_read(&self.v, &json!(family)).await;
        new_head["head"] = json!(head.id);
        new_head["relationships"] = others.into();
        Some(new_head)
    }

    /// The change that `step` asks for: its kind and form. `None` when nothing
    /// fits.
    async fn form(&mut self, step: &Step) -> Option<(&'static str, Value)> {
        match step {
            Step::Birth {
                family,
                child,
                back,
            } => {
                let family = pick(&self.lived_in().await, *family)?;
                let mut child = self.describe(*child, "child");
                child["nik"] = Value::Null;
                child["birth_date"] = Value::Null;
                let mut form = as_read(&self.v, &json!(family)).await;
                form["header"] = header(&self.day(*back));
                form["child"] = child;
                Some(("birth", form))
            }
            Step::Death { who, back } => {
                let there = self.there().await;
                let one = pick(&there, *who)?;
                let read = as_read(&self.v, &json!(one.family_id)).await;
                let new_head = self.new_head(one.family_id, &[one.id].into()).await;
                let form = json!({
                    "header": header(&self.day(*back)), "resident": one.id,
                    "updated_at": read["updated_at"], "new_head": new_head,
                });
                Some(("death", form))
            }
            Step::Arrive {
                target,
                members,
                returning,
                back,
            } => {
                let form = self.arrival(*target, members, *returning, *back).await?;
                Some(("arrival", form))
            }
            Step::Depart { family, one, back } => {
                let family = pick(&self.lived_in().await, *family)?;
                let mut going = self.there().await;
                going.retain(|one| one.family_id == family);
                if let Some(one) = one {
                    going = vec![pick(&going, *one)?];
                }
                let going: BTreeSet<Uuid> = going.iter().map(|one| one.id).collect();
                let mut form = as_read(&self.v, &json!(family)).await;
                form["header"] = header(&self.day(*back));
                form["new_head"] = json!(self.new_head(family, &going).await);
                form["residents"] = json!(going);
                Some(("departure", form))
            }
            Step::Move { families, rt, back } => {
                let there = self.lived_in().await;
                let chosen = families.iter().filter_map(|one| pick(&there, *one));
                let mut read = Vec::new();
                for family in chosen.collect::<BTreeSet<_>>() {
                    read.push(as_read(&self.v, &json!(family)).await);
                }
                let form = json!({
                    "header": header(&self.day(*back)), "rt_id": self.rt(*rt).await,
                    "families": read,
                });
                (!there.is_empty()).then_some(("move", form))
            }
            Step::Regroup {
                movers,
                target,
                back,
            } => {
                let form = self.regroup(movers, *target, *back).await?;
                Some(("regroup", form))
            }
            _ => None,
        }
    }

    async fn there(&self) -> Vec<Person> {
        let mut people = self.people().await;
        people.retain(Person::is_there);
        people
    }

    async fn arrival(
        &mut self,
        target: Target,
        members: &[Newcomer],
        returning: Option<Index>,
        back: i64,
    ) -> Option<Value> {
        let joins = matches!(target, Target::LivedIn(_));
        let mut arriving: Vec<Value> = Vec::new();
        for one in members {
            let is_head = arriving.is_empty() && !joins;
            arriving.push(self.describe(*one, if is_head { "head" } else { "relative" }));
        }
        let mut back_again = Vec::new();
        if let Some(who) = returning {
            let mut left = self.people().await;
            left.retain(|one| one.state == "left" && one.nik.is_some());
            if let Some(one) = pick(&left, who) {
                arriving[0]["name"] = one.name.into();
                arriving[0]["nik"] = one.nik.into();
                back_again.push(one.id);
            }
        }
        let family = match target {
            Target::LivedIn(family) => {
                let family = pick(&self.lived_in().await, family)?;
                let mut read = as_read(&self.v, &json!(family)).await;
                read["members"] = arriving.into();
                json!({"join": read})
            }
            Target::New { rt } => {
                let card = self.number("010120");
                self.card(card, rt, arriving).await
            }
            Target::Emptied { family, rt } => {
                let (_, card) = pick(&self.emptied().await, family)?;
                self.card(card, rt, arriving).await
            }
        };
        Some(json!({
            "header": header(&self.day(back)), "family": family, "returning": back_again,
        }))
    }

    /// A Family that arrives with a card of its own.
    async fn card(&self, number: String, rt: usize, members: Vec<Value>) -> Value {
        json!({"new": {
            "id": Uuid::new_v4(), "rt_id": self.rt(rt).await, "card_number": number,
            "members": members,
        }})
    }

    async fn regroup(&mut self, movers: &[Index], target: Target, back: i64) -> Option<Value> {
        let mut there = self.there().await;
        let mut is_new = true;
        let target = match target {
            Target::New { rt } => json!({"new": {
                "id": Uuid::new_v4(), "rt_id": self.rt(rt).await,
                "card_number": self.number("010120"),
            }}),
            Target::LivedIn(family) => {
                let family = pick(&self.lived_in().await, family)?;
                there.retain(|one| one.family_id != family);
                is_new = false;
                json!({"existing": as_read(&self.v, &json!(family)).await})
            }
            Target::Emptied { family, .. } => {
                let (family, _) = pick(&self.emptied().await, family)?;
                json!({"existing": as_read(&self.v, &json!(family)).await})
            }
        };
        let mut going: Vec<Person> = Vec::new();
        for one in movers.iter().filter_map(|who| pick(&there, *who)) {
            if going.iter().all(|other| other.id != one.id) {
                going.push(one);
            }
        }
        if going.is_empty() {
            return None;
        }
        let ids: BTreeSet<Uuid> = going.iter().map(|one| one.id).collect();
        let families: BTreeSet<Uuid> = going.iter().map(|one| one.family_id).collect();
        let (mut sources, mut new_heads) = (Vec::new(), Vec::new());
        for family in families {
            sources.push(as_read(&self.v, &json!(family)).await);
            new_heads.extend(self.new_head(family, &ids).await);
        }
        let relationship = |place| {
            if is_new && place == 0 {
                "head"
            } else {
                "relative"
            }
        };
        let movers: Vec<Value> = (0..)
            .zip(&going)
            .map(|(n, one)| json!({"resident": one.id, "relationship": relationship(n)}))
            .collect();
        Some(json!({
            "header": header(&self.day(back)), "target": target, "movers": movers,
            "sources": sources, "new_heads": new_heads,
        }))
    }

    /// Send a write. One that is refused must have changed nothing.
    async fn send(&mut self, method: Method, path: &str, body: &Value) -> Reply {
        let before = self.v.digests().await;
        let admin = Some(&self.v.admin);
        let reply = self.v.h.call(method, path, admin, Some(body.clone())).await;
        if !reply.status.is_success() {
            assert!(
                reply.status.is_client_error(),
                "{path}: {} for {body}",
                reply.body
            );
            assert_eq!(self.v.digests().await, before, "{path}: {}", reply.body);
            self.done("refused");
        }
        reply
    }

    /// The first day that no stored month has.
    async fn first_open(&self) -> Date {
        sqlx::query_scalar("SELECT (max(month) + interval '1 month')::date FROM recap_months")
            .fetch_one(&self.v.h.pool)
            .await
            .unwrap()
    }

    async fn record(&mut self, kind: &'static str, mut form: Value) {
        let path = format!("{CHANGES}/{kind}s");
        let is_return = form["returning"]
            .as_array()
            .is_some_and(|one| !one.is_empty());
        // The refusal names the first day that is allowed, as far as it looked.
        for _ in 0..4 {
            let reply = self.send(Method::POST, &path, &form).await;
            if reply.status == StatusCode::CREATED {
                self.done(kind);
                if is_return {
                    self.done("return");
                }
                let first_open = self.first_open().await.to_string();
                if form["header"]["happened_on"].as_str().unwrap() < first_open.as_str() {
                    self.done("late change");
                }
                return;
            }
            if reply.body["code"] != "event_date_too_early" {
                return;
            }
            form["header"]["happened_on"] = reply.body["about"]["date"].clone();
        }
    }

    async fn correct(&mut self, who: Index, field: &str) {
        let Some(one) = pick(&self.there().await, who) else {
            return;
        };
        let family = json!(one.family_id);
        let mut form = self.v.h.form(&self.v.admin, &family).await;
        let members = form["members"].as_array_mut().unwrap();
        let member = members.iter_mut().find(|m| m["id"] == json!(one.id));
        let value = &mut member.unwrap()[field];
        *value = match value.as_str().unwrap() {
            "male" => "female",
            "female" => "male",
            "wni" => "wna",
            _ => "wni",
        }
        .into();
        let path = format!("{FAMILIES}/{}", one.family_id);
        let reply = self.send(Method::PUT, &path, &form).await;
        if reply.status == StatusCode::OK {
            self.done("correction");
        }
    }

    async fn void(&mut self, change: Index, rather_counted: bool) {
        let standing: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, counted_in IS NOT NULL FROM population_changes
             WHERE voided_at IS NULL ORDER BY seq",
        )
        .fetch_all(&self.v.h.pool)
        .await
        .unwrap();
        let mut choice = standing.clone();
        if rather_counted && standing.iter().any(|(_, counted)| *counted) {
            choice.retain(|(_, counted)| *counted);
        }
        let Some((mut change, _)) = pick(&choice, change) else {
            return;
        };
        let mut body = json!({"reason": "Salah catat"});
        // The refusal names the change that has to go first.
        for _ in 0..8 {
            let path = format!("{CHANGES}/{change}/void");
            let reply = self.send(Method::POST, &path, &body).await;
            let about = &reply.body["about"];
            match reply.body["code"].as_str() {
                None => {
                    self.done("void");
                    if standing.contains(&(change, true)) {
                        self.done("counted void");
                    }
                    return;
                }
                Some("newer_change") => {
                    change = about["change_id"].as_str().unwrap().parse().unwrap();
                }
                // The answer is enough when it asks about one Family.
                Some("relationships_needed") if body["relationships"].is_null() => {
                    let asked = about["resident_ids"].as_array().unwrap();
                    let answers = (0..).zip(asked).map(|(place, one)| {
                        let relationship = if place == 0 { "head" } else { "relative" };
                        json!({"resident": one, "relationship": relationship})
                    });
                    body["relationships"] = answers.collect::<Vec<_>>().into();
                }
                Some(_) => return,
            }
        }
    }

    async fn get(&self, path: &str) -> Value {
        let reply = self.v.h.get(path, &self.v.admin).await;
        assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
        reply.body
    }

    /// Do `action` with the month where the list offers it, which must work, or ask
    /// it of any other one, which must be refused. Tells whether it was done.
    async fn on_a_month(&mut self, action: &'static str, otherwise: Index) -> bool {
        let list = self.get(MONTHS).await;
        let list = list.as_array().unwrap();
        let offers = |line: &&Value| line["can"].as_array().unwrap().contains(&json!(action));
        let offered = list.iter().find(offers);
        let Some(line) = offered.cloned().or_else(|| pick(list, otherwise)) else {
            return false;
        };
        let month = line["month"].as_str().unwrap()[..7].to_owned();
        let body = match action {
            "send" => self.v.sending(&month, &self.v.today().to_string()).await,
            _ => json!({}),
        };
        let path = format!("{MONTHS}/{month}");
        let before = (self.get(&path).await, self.tables().await);
        let reply = self
            .send(Method::POST, &format!("{path}/{action}"), &body)
            .await;
        if offered.is_none() {
            assert_eq!(reply.status, StatusCode::CONFLICT, "{action} {month}");
            return false;
        }
        assert_eq!(
            reply.status,
            StatusCode::NO_CONTENT,
            "{action} {month}: {}",
            reply.body
        );
        self.done(action);
        match action {
            "close" => {
                self.untouched = Some(Untouched {
                    month: month.clone(),
                    before,
                    after: self.tables().await,
                });
                self.closed(&month).await;
            }
            "reopen" => {
                let untouched = self.untouched.take();
                if let Some(untouched) = untouched.filter(|one| one.after == before.1) {
                    assert_eq!(untouched.month, month);
                    let now = (self.get(&path).await, self.tables().await);
                    assert_eq!(now, untouched.before, "reopening {month} left a trace");
                    self.done("reopen unchanged");
                }
                self.stored.pop_last();
            }
            _ => {}
        }
        true
    }

    /// Every table but the Audit Log, which keeps what was done.
    async fn tables(&self) -> BTreeMap<String, String> {
        let mut tables = self.v.digests().await;
        tables.remove(AUDIT_LOG).unwrap();
        tables
    }

    /// What was stored of a month that was just closed agrees with itself.
    async fn closed(&mut self, month: &str) {
        let stored = self.stored_now().await;
        let (day, held) = stored.last_key_value().unwrap();
        assert_eq!(day.to_string()[..7], *month);
        assert!(
            self.first_open().await <= self.v.today(),
            "{month} is not over"
        );
        let closed = "SELECT count(*) FROM recap_months WHERE state = 'closed'";
        assert_eq!(
            self.v.count(closed).await,
            1,
            "one before {month} is not Sent"
        );
        self.stored.insert(*day, held.clone());
        let total = &self.get(&format!("{MONTHS}/{month}")).await["total"]["closing"];
        let columns = total["people"].as_object().unwrap().values();
        let people: i64 = columns.map(|count| count.as_i64().unwrap()).sum();
        let (figures, listed): (Value, i64) = sqlx::query_as(
            "SELECT figures, (SELECT count(*) FROM recap_people p WHERE p.month = m.month)
             FROM recap_months m WHERE month = $1",
        )
        .bind(day)
        .fetch_one(&self.v.h.pool)
        .await
        .unwrap();
        assert_eq!((&figures["people"], listed), (&json!(people), people));
        assert_eq!(figures["families"], total["families"]);
    }

    /// Everything that is stored of each month and must never change: its recap,
    /// people, figures and prints, and which changes and voids it counted.
    async fn stored_now(&self) -> BTreeMap<Date, String> {
        let rows: Vec<(Date, String)> = sqlx::query_as(
            "SELECT m.month, concat_ws(' ',
                 md5(m.recap::text), md5(m.figures::text), m.stored_at, m.stored_by,
                 (SELECT md5(string_agg(p::text, ' ' ORDER BY resident_id))
                  FROM recap_people p WHERE p.month = m.month),
                 (SELECT string_agg(concat(kind, md5(pdf), resident_ids), ' ' ORDER BY kind)
                  FROM recap_prints p WHERE p.month = m.month),
                 (SELECT string_agg(c.id::text, ' ' ORDER BY seq)
                  FROM population_changes c WHERE c.counted_in = m.month), 'voids',
                 (SELECT string_agg(c.id::text, ' ' ORDER BY seq)
                  FROM population_changes c WHERE c.void_counted_in = m.month))
             FROM recap_months m WHERE m.state <> 'baseline'",
        )
        .fetch_all(&self.v.h.pool)
        .await
        .unwrap();
        rows.into_iter().collect()
    }

    async fn apply(&mut self, step: &Step) {
        match step {
            Step::Wait { days: 0 } => {}
            Step::Wait { days } => {
                let moment = self.v.h.clock.now_for_test() + Duration::days(*days);
                self.v.later(moment).await;
            }
            Step::Correct { who, field } => self.correct(*who, field).await,
            Step::Void { change, counted } => self.void(*change, *counted).await,
            Step::Close { twice, otherwise } => {
                if self.on_a_month("close", *otherwise).await && *twice {
                    assert!(self.on_a_month("reopen", *otherwise).await);
                    assert!(self.on_a_month("close", *otherwise).await);
                }
            }
            Step::Reopen { otherwise } => {
                self.on_a_month("reopen", *otherwise).await;
            }
            Step::Send { otherwise } => {
                self.on_a_month("send", *otherwise).await;
            }
            step => {
                if let Some((kind, form)) = self.form(step).await {
                    self.record(kind, form).await;
                }
            }
        }
    }

    async fn check(&self) {
        self.v.agrees().await;
        assert_eq!(
            self.stored_now().await,
            self.stored,
            "a stored month changed"
        );
        self.events_lead_home().await;
    }

    /// The events of everyone who lives here end where they live now. Those who
    /// never had one that names a place live where they did at the Baseline. One
    /// that ends with an Arrival names only a place outside.
    async fn events_lead_home(&self) {
        for person in self.there().await {
            let told = self.get(&format!("{RESIDENTS}/{}", person.id)).await;
            let events = told["events"].as_array().unwrap();
            let last = events.iter().rfind(|event| event["voided"] == false);
            let place = match last {
                Some(event) if event["kind"] == "arrival" => continue,
                Some(event) => event["place"].as_str().unwrap().to_owned(),
                None => {
                    let recorded = [&self.v.couple, &self.v.alone].into_iter().find(|family| {
                        let members = family["members"].as_array().unwrap();
                        members.iter().any(|one| one["id"] == json!(person.id))
                    });
                    written(&recorded.unwrap()["place"])
                }
            };
            assert_eq!(place, written(&told["family"]["place"]), "{events:#?}");
        }
    }
}

/// A place as an event tells it.
fn written(place: &Value) -> String {
    format!(
        "Dusun {}, RW {:03}, RT {:03}",
        place["hamlet"].as_str().unwrap(),
        place["rw"].as_i64().unwrap(),
        place["rt"].as_i64().unwrap()
    )
}

/// A database for each case, copied from one where the Baseline is locked.
#[derive(Clone)]
struct Databases {
    template: PgConnectOptions,
    copy: String,
}

impl Databases {
    async fn run(&self, sql: String) {
        let server = self.template.clone().database("postgres");
        let mut conn = PgConnection::connect_with(&server).await.unwrap();
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&mut conn)
            .await
            .unwrap();
        conn.close().await.unwrap();
    }

    async fn drop_copy(&self) {
        let copy = &self.copy;
        self.run(format!("DROP DATABASE IF EXISTS \"{copy}\" WITH (FORCE)"))
            .await;
    }

    async fn copy(&self) -> PgPool {
        // A case that failed leaves its own behind.
        self.drop_copy().await;
        let (copy, template) = (&self.copy, self.template.get_database().unwrap());
        self.run(format!(
            "CREATE DATABASE \"{copy}\" TEMPLATE \"{template}\""
        ))
        .await;
        PgPoolOptions::new()
            .max_connections(5)
            .connect_with(self.template.clone().database(copy))
            .await
            .unwrap()
    }
}

async fn play(databases: &Databases, village: &(Value, Value), steps: &[Step]) -> Tally {
    let pool = databases.copy().await;
    let h = Harness::new(pool.clone()).await;
    let mut play = Play {
        v: Village {
            admin: h.admin().await,
            h,
            couple: village.0.clone(),
            alone: village.1.clone(),
        },
        stored: BTreeMap::new(),
        untouched: None,
        given: 0,
        tally: Tally::new(),
    };
    for step in steps {
        play.apply(step).await;
        play.check().await;
    }
    pool.close().await;
    play.tally
}

/// 24 cases, or as many as `PROPTEST_CASES` says. Proptest itself reads that and
/// `PROPTEST_RNG_SEED`.
fn config() -> ProptestConfig {
    let mut config = ProptestConfig {
        failure_persistence: None,
        // A case takes seconds.
        max_shrink_time: 180_000,
        ..ProptestConfig::default()
    };
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = CASES;
    }
    config
}

/// Play the cases of one runner. Answers with what failed, if anything.
async fn run(
    config: ProptestConfig,
    template: PgConnectOptions,
    village: (Value, Value),
    tally: Arc<Mutex<Tally>>,
) -> Option<String> {
    // A longer name would be cut, and that of the template is as long as one gets.
    let copy = format!("pranata_random_{}", Uuid::new_v4().simple());
    let seed = config.rng_seed;
    let databases = Databases { template, copy };
    let played = databases.clone();
    // The runner is not async, so it waits for each case on a thread of its own.
    let runtime = tokio::runtime::Handle::current();
    let result = tokio::task::spawn_blocking(move || {
        TestRunner::new(config).run(&vec(step(), STEPS), |steps| {
            let done = runtime.block_on(play(&played, &village, &steps));
            let mut tally = tally.lock().unwrap();
            for (what, times) in done {
                *tally.entry(what).or_default() += times;
            }
            Ok(())
        })
    })
    .await
    .unwrap();
    databases.drop_copy().await;
    let failure = match result {
        Ok(()) => return None,
        Err(TestError::Fail(reason, steps)) => format!("{reason}\nafter {steps:#?}"),
        Err(TestError::Abort(reason)) => reason.to_string(),
    };
    Some(format!(
        "PROPTEST_RNG_SEED={seed} plays this again:\n{failure}"
    ))
}

#[sqlx::test]
async fn random_months_add_up(pool: PgPool) {
    let template = (*pool.connect_options()).clone();
    let v = Village::new(pool.clone()).await;
    let village = (v.couple.clone(), v.alone.clone());
    // Only a database that nobody uses can be copied.
    drop(v);
    pool.close().await;

    let config = config();
    let cases = config.cases;
    let tally = Arc::new(Mutex::new(Tally::new()));
    let runner = |rng_seed| {
        let config = ProptestConfig {
            cases: cases.div_ceil(RUNNERS),
            rng_seed,
            ..config.clone()
        };
        run(
            config,
            template.clone(),
            village.clone(),
            Arc::clone(&tally),
        )
    };
    if let RngSeed::Fixed(_) = config.rng_seed {
        let failure = runner(config.rng_seed).await;
        assert!(failure.is_none(), "{}", failure.unwrap_or_default());
        return;
    }
    let drawn = || RngSeed::Fixed(Uuid::new_v4().as_u64_pair().0);
    for round in 1..=ROUNDS {
        let (one, two, three) = tokio::join!(runner(drawn()), runner(drawn()), runner(drawn()));
        let failures: Vec<String> = [one, two, three].into_iter().flatten().collect();
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));

        let tally = tally.lock().unwrap();
        println!("{} cases: {tally:?}", round * cases);
        let times = |what: &str| tally.get(what).copied().unwrap_or_default();
        let rare = REACHED.into_iter().filter(|what| times(what) < AT_LEAST);
        let rare: Vec<&str> = rare.collect();
        // Someone who asks for fewer cases wants to be quick.
        if rare.is_empty() || cases < CASES {
            return;
        }
        assert!(round < ROUNDS, "hardly any {rare:?} in {tally:?}");
    }
}
