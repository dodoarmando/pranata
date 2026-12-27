//! A Village after the lock, for the tests of dated changes, and what they ask
//! of it.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use pranata::{
    ids::ResidentId,
    population::recap::{Four, Month, MonthRecap, facts::facts, recap},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Date, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use super::{BASELINE, FAMILIES, Harness, Reply, Session, add, assert_problem, child, family};

pub const CHANGES: &str = "/api/admin/population/changes";

/// A Village whose Baseline is locked with November 2026 as its first month:
/// Sutrisno, his wife Wagiyem and their child Budi in Mawar, and Kartini alone
/// in Melati. It is 25 November, 15:00.
pub struct Village {
    pub h: Harness,
    pub admin: Session,
    pub couple: Value,
    pub alone: Value,
}

impl Village {
    pub async fn new(pool: PgPool) -> Self {
        let h = Harness::new(pool).await;
        let admin = h.admin().await;
        let mut couple = family(&h).await;
        add(&mut couple, child("Budi"));
        let couple = h.save(&admin, &couple).await;
        let alone = json!({
            "id": Uuid::new_v4(), "rt_id": h.rt(2, 1).await,
            "members": [{"name": "Kartini", "sex": "female", "relationship": "head"}],
        });
        let alone = h.save(&admin, &alone).await;
        h.ready_to_lock().await;
        let reply = h
            .post(BASELINE, &admin, json!({"first_month": "2026-11-01"}))
            .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
        Self {
            h,
            admin,
            couple,
            alone,
        }
    }

    pub async fn send(&self, kind: &str, body: &Value) -> Reply {
        let path = format!("{CHANGES}/{kind}");
        self.h.post(&path, &self.admin, body.clone()).await
    }

    /// Record a change that must be new, and see that the recap agrees.
    pub async fn record(&self, kind: &str, body: &Value) -> Value {
        let reply = self.send(kind, body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        self.agrees().await;
        reply.body
    }

    /// A Family as it is now, with its token.
    pub async fn family(&self, id: &Value) -> Value {
        let path = format!("{FAMILIES}/{}", id.as_str().unwrap());
        let reply = self.h.get(&path, &self.admin).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    pub async fn birth(&self, on: &str) -> Value {
        json!({
            "header": header(on),
            "family": self.couple["id"],
            "updated_at": self.family(&self.couple["id"]).await["updated_at"],
            "child": newborn("Sari"),
        })
    }

    pub async fn death(&self, family: &Value, member: usize, on: &str) -> Value {
        let family = self.family(&family["id"]).await;
        json!({
            "header": header(on),
            "resident": family["members"][member]["id"],
            "updated_at": family["updated_at"],
            "place": "RSUD",
        })
    }

    /// Everyone who still lives in the Family goes.
    pub async fn departure(&self, family: &Value, on: &str) -> Value {
        let family = self.family(&family["id"]).await;
        let residents: Vec<&Value> = family["members"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|member| member["state"] == "active")
            .map(|member| &member["id"])
            .collect();
        json!({
            "header": header(on),
            "to": "Pekanbaru",
            "family": family["id"],
            "updated_at": family["updated_at"],
            "residents": residents,
        })
    }

    /// Someone new founds a Family at an RT of Mawar.
    pub async fn arrival(&self, rt: i16, on: &str) -> Value {
        json!({
            "header": header(on),
            "from": "Dumai",
            "family": {"new": {
                "id": Uuid::new_v4(), "rt_id": self.h.rt(1, rt).await,
                "members": [person("Tini", "head")],
            }},
        })
    }

    /// People join the couple's Family.
    pub async fn joining(&self, on: &str, members: Value) -> Value {
        json!({
            "header": header(on),
            "from": "Dumai",
            "family": {"join": {
                "family": self.couple["id"],
                "updated_at": self.family(&self.couple["id"]).await["updated_at"],
                "members": members,
            }},
        })
    }

    /// Every open month until today.
    pub async fn months(&self) -> Vec<MonthRecap> {
        let mut conn = self.h.pool.acquire().await.unwrap();
        let facts = facts(&mut conn).await.unwrap();
        recap(&facts, Month::of(self.today())).unwrap()
    }

    /// What each open month counts in each Hamlet, as [`row`] writes it.
    pub async fn rows(&self) -> Vec<(String, [i64; 6])> {
        let hamlets: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, name FROM region_units WHERE level = 'hamlet' ORDER BY name",
        )
        .fetch_all(&self.h.pool)
        .await
        .unwrap();
        let mut rows = Vec::new();
        for month in self.months().await {
            let last = month.month.last_day();
            for (hamlet, name) in &hamlets {
                let Some(row) = month.rows.get(hamlet) else {
                    continue;
                };
                let counts = [
                    &row.opening.people,
                    &row.born,
                    &row.arrived,
                    &row.died,
                    &row.left,
                    &row.closing.people,
                ];
                let name = format!("{}-{:02} {name}", last.year(), u8::from(last.month()));
                rows.push((name, counts.map(sum)));
            }
        }
        rows
    }

    /// The newest open month closes with everyone who lives here now, in the
    /// Hamlet of their Family.
    pub async fn agrees(&self) {
        let months = self.months().await;
        let closing = months.last().unwrap();
        let counted: BTreeMap<Uuid, (Uuid, Uuid, String, String)> = closing
            .people
            .iter()
            .map(|(ResidentId(id), one)| {
                let sex = one.sex.as_str().to_owned();
                let citizenship = one.citizenship.as_str().to_owned();
                (*id, (one.family.0, one.hamlet, sex, citizenship))
            })
            .collect();
        let rows: Vec<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT r.id, r.family_id, rw.parent_id, r.sex, r.citizenship
             FROM residents r
             JOIN families f ON f.id = r.family_id
             JOIN region_units rt ON rt.id = f.rt_id
             JOIN region_units rw ON rw.id = rt.parent_id
             WHERE r.state = 'active'",
        )
        .fetch_all(&self.h.pool)
        .await
        .unwrap();
        let there: BTreeMap<_, _> = rows
            .into_iter()
            .map(|(id, family, hamlet, sex, citizenship)| (id, (family, hamlet, sex, citizenship)))
            .collect();
        assert_eq!(counted, there);
        assert_eq!(self.counted_apart(&months).await, balances(&months));
        for month in &months {
            for row in month.rows.values() {
                let four = |four: &Four| [four.wna_l, four.wna_p, four.wni_l, four.wni_p];
                for column in 0..4 {
                    assert_eq!(
                        four(&row.opening.people)[column]
                            + four(&row.born)[column]
                            + four(&row.arrived)[column]
                            - four(&row.died)[column]
                            - four(&row.left)[column],
                        four(&row.closing.people)[column],
                        "{row:?}"
                    );
                }
            }
        }
    }

    /// How many people and Families each Hamlet has at the end of each of
    /// `months`, counted without the recap: everyone where the last change up to
    /// then put them, and every Family where its last one did. It knows neither
    /// voids nor what a stored month counted.
    async fn counted_apart(&self, months: &[MonthRecap]) -> Vec<BTreeMap<Uuid, (usize, usize)>> {
        let pool = &self.h.pool;
        let stored: (Date, i64) = sqlx::query_as("SELECT max(month), count(*) FROM recap_months")
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(stored.1, 1, "only the Baseline is stored");
        let baseline: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT resident_id, family_id FROM recap_people")
                .fetch_all(pool)
                .await
                .unwrap();
        // In the order in which they were recorded.
        let places: Vec<(Date, Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT c.happened_on, r.resident_id, r.family_after, r.state_after = 'active'
             FROM population_changes c JOIN population_change_residents r ON r.change_id = c.id
             WHERE (r.family_before, r.state_before)
                   IS DISTINCT FROM (r.family_after, r.state_after)
             ORDER BY c.seq",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        let moves: Vec<(Date, Uuid, Option<Uuid>, Uuid)> = sqlx::query_as(
            "SELECT c.happened_on, f.family_id, f.rt_before, f.rt_after
             FROM population_changes c JOIN population_change_families f ON f.change_id = c.id
             ORDER BY c.seq",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        let now: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT id, rt_id FROM families")
            .fetch_all(pool)
            .await
            .unwrap();
        let hamlets: BTreeMap<Uuid, Uuid> = sqlx::query_as(
            "SELECT rt.id, rw.parent_id FROM region_units rt
             JOIN region_units rw ON rw.id = rt.parent_id WHERE rt.level = 'rt'",
        )
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
        .collect();

        let mut counts = Vec::new();
        for month in months {
            let end = month.month.last_day();
            let mut families: BTreeMap<Uuid, Uuid> = baseline.iter().copied().collect();
            for (_, resident, family, active) in places.iter().filter(|(on, ..)| *on <= end) {
                if *active {
                    families.insert(*resident, *family);
                } else {
                    families.remove(resident);
                }
            }
            let mut rts: BTreeMap<Uuid, Uuid> = now.iter().copied().collect();
            // Back to where each was before its first change, then forward.
            for (_, family, before, _) in moves.iter().rev() {
                before.map(|rt| rts.insert(*family, rt));
            }
            for (_, family, _, after) in moves.iter().filter(|(on, ..)| *on <= end) {
                rts.insert(*family, *after);
            }
            let mut there: BTreeMap<Uuid, (usize, BTreeSet<Uuid>)> = BTreeMap::new();
            for family in families.values() {
                let (people, families) = there.entry(hamlets[&rts[family]]).or_default();
                *people += 1;
                families.insert(*family);
            }
            let sizes = there
                .into_iter()
                .map(|(hamlet, (people, families))| (hamlet, (people, families.len())));
            counts.push(sizes.collect());
        }
        counts
    }

    pub fn today(&self) -> Date {
        let jakarta = UtcOffset::from_hms(7, 0, 0).unwrap();
        self.h.clock.now_for_test().to_offset(jakarta).date()
    }

    /// Go to a later moment and sign in again, since a session ends after 12
    /// hours.
    pub async fn later(&mut self, moment: OffsetDateTime) {
        self.h.clock.advance(moment - self.h.clock.now_for_test());
        self.admin = self.h.admin().await;
    }

    pub async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql)
            .fetch_one(&self.h.pool)
            .await
            .unwrap()
    }

    /// Runtime SQL, as everything these tests do beside the API.
    pub async fn run(&self, sql: &'static str) {
        sqlx::query(sql).execute(&self.h.pool).await.unwrap();
    }

    /// `(name, state, relationship)` in the order of the card.
    pub async fn members(&self, id: &Value) -> Vec<(String, String, String)> {
        let family = self.family(id).await;
        let text = |member: &Value, field: &str| member[field].as_str().unwrap().to_owned();
        family["members"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| (text(m, "name"), text(m, "state"), text(m, "relationship")))
            .collect()
    }
}

/// How many people and Families each Hamlet closes each month with, as the recap
/// has it. One where nobody lives is left out.
fn balances(months: &[MonthRecap]) -> Vec<BTreeMap<Uuid, (usize, usize)>> {
    let closing = |month: &MonthRecap| {
        let rows = month.rows.iter().map(|(hamlet, row)| {
            let people = usize::try_from(sum(&row.closing.people)).unwrap();
            let families = usize::try_from(row.closing.families).unwrap();
            (*hamlet, (people, families))
        });
        rows.filter(|(_, (people, _))| *people > 0).collect()
    };
    months.iter().map(closing).collect()
}

fn sum(four: &Four) -> i64 {
    four.wna_l + four.wna_p + four.wni_l + four.wni_p
}

pub fn header(on: &str) -> Value {
    json!({"id": Uuid::new_v4(), "happened_on": on})
}

pub fn newborn(name: &str) -> Value {
    json!({"name": name, "sex": "female", "relationship": "child", "citizenship": "wni"})
}

/// Someone with everything an arrival asks for.
pub fn person(name: &str, relationship: &str) -> Value {
    json!({
        "name": name, "sex": "female", "relationship": relationship,
        "birth_date": "1990-08-17", "citizenship": "wni",
    })
}

pub fn line(name: &str, state: &str, relationship: &str) -> (String, String, String) {
    (name.to_owned(), state.to_owned(), relationship.to_owned())
}

/// One Hamlet in one month: how many people there are when it opens, are born,
/// arrive, die, leave, and are there when it closes.
pub fn row(name: &str, people: [i64; 6]) -> (String, [i64; 6]) {
    (name.to_owned(), people)
}

#[track_caller]
pub fn assert_error(reply: &Reply, field: &str, code: &str) {
    assert_problem(reply, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    let errors = reply.body["errors"].as_array().unwrap();
    assert!(
        errors.contains(&json!({"field": field, "code": code})),
        "no {field}/{code} in {}",
        reply.body
    );
}

#[track_caller]
pub fn assert_too_early(reply: &Reply, change: &Value) {
    assert_problem(
        reply,
        StatusCode::UNPROCESSABLE_ENTITY,
        "event_date_too_early",
    );
    assert_eq!(
        reply.body["about"],
        json!({"change_id": change["id"], "date": change["happened_on"]})
    );
}

/// Send `body` twice at once and once more; then with other content.
pub async fn repeats(v: &Village, kind: &str, body: &Value, people: i64) {
    let before = v.count("SELECT count(*) FROM population_changes").await;
    let (one, two) = tokio::join!(v.send(kind, body), v.send(kind, body));
    let again = v.send(kind, body).await;
    let mut statuses = [one.status, two.status];
    statuses.sort_unstable();
    assert_eq!(
        statuses,
        [StatusCode::OK, StatusCode::CREATED],
        "{kind}: {} {}",
        one.body,
        two.body
    );
    assert_eq!(again.status, StatusCode::OK, "{kind}: {}", again.body);
    assert_eq!(one.body, two.body, "{kind}");
    assert_eq!(one.body, again.body, "{kind}");

    let mut other = body.clone();
    other["header"]["happened_on"] = "2026-11-21".into();
    let reply = v.send(kind, &other).await;
    assert_problem(&reply, StatusCode::CONFLICT, "stale_write");

    let after = v.count("SELECT count(*) FROM population_changes").await;
    assert_eq!(after, before + 1, "{kind}");
    let active = v
        .count("SELECT count(*) FROM residents WHERE state = 'active'")
        .await;
    assert_eq!(active, people, "{kind}");
    v.agrees().await;
}
