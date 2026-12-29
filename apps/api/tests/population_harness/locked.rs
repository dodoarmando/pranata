//! A Village after the lock, for the tests of dated changes, and what they ask
//! of it.

use std::collections::{BTreeMap, BTreeSet};

use axum::http::StatusCode;
use pranata::{
    ids::{FamilyId, ResidentId},
    population::{
        Counted,
        lists::{Citizenship, Sex},
        recap::{
            Balance, Four, Month, MonthRecap,
            facts::facts,
            recap,
            stored::{Counts, MonthContent},
        },
    },
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Date, OffsetDateTime, UtcOffset};
use uuid::Uuid;

use super::{BASELINE, FAMILIES, Harness, Reply, Session, add, assert_problem, child, family};

pub const CHANGES: &str = "/api/admin/population/changes";
pub const MONTHS: &str = "/api/admin/population/months";

/// A moment at which no month was closed.
pub const NEVER: &str = "2026-01-01T00:00:00Z";

/// The table that a change leaves an entry in, whatever becomes of the rest.
pub const AUDIT_LOG: &str = "audit_entries";

/// The table of Temporary Stays, which no count looks at.
pub const STAYS_TABLE: &str = "temporary_stays";

/// The start of a query: what the months count since the Baseline, stored ones
/// included, each with the day from which it does. That is a change that stands
/// or that a stored month counted, and the void of one that a stored month
/// counted, as the opposite from the first day of its month on.
macro_rules! steps {
    () => {
        "WITH first_open AS (
             SELECT (max(month) + interval '1 month')::date AS day FROM recap_months
         ), steps AS (
             SELECT id, kind, seq, GREATEST(happened_on, COALESCE(counted_in, day)) AS on,
                    false AS void
             FROM population_changes, first_open
             WHERE counted_in IS NOT NULL OR voided_at IS NULL
             UNION ALL
             SELECT id, kind, void_seq, COALESCE(void_counted_in, day), true
             FROM population_changes, first_open
             WHERE counted_in IS NOT NULL AND voided_at IS NOT NULL
         ) "
    };
}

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

    pub async fn void(&self, change: &Value, body: Value) -> Reply {
        let path = format!("{CHANGES}/{}/void", change["id"].as_str().unwrap());
        self.h.post(&path, &self.admin, body).await
    }

    /// Void a change, which must succeed, and see that the recap agrees.
    pub async fn voided(&self, change: &Value) -> Value {
        let reply = self.void(change, json!({"reason": "Salah catat"})).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        self.agrees().await;
        reply.body
    }

    /// Ask for something to be done with a month: `close`, `reopen` or `send`.
    pub async fn ask(&self, month: &str, action: &str, body: Value) -> Reply {
        let path = format!("{MONTHS}/{month}/{action}");
        self.h.post(&path, &self.admin, body).await
    }

    /// As [`Self::ask`], which must succeed, and the recap agrees after it.
    pub async fn done(&self, month: &str, action: &str, body: Value) {
        let reply = self.ask(month, action, body).await;
        assert_eq!(
            reply.status,
            StatusCode::NO_CONTENT,
            "{action} {month}: {}",
            reply.body
        );
        self.agrees().await;
    }

    /// What marks a closed month as Sent on a day, as someone who just looked at
    /// it sends it. An open one has no such moment, so it gets [`NEVER`].
    pub async fn sending(&self, month: &str, sent_on: &str) -> Value {
        let path = format!("{MONTHS}/{month}");
        let month = self.h.get(&path, &self.admin).await.body;
        let closed_at = month["closed_at"].as_str().unwrap_or(NEVER);
        json!({"sent_on": sent_on, "closed_at": closed_at})
    }

    /// Close the first open month, once the one before it is Sent.
    pub async fn store_month(&self) {
        let closed: Option<Date> =
            sqlx::query_scalar("SELECT month FROM recap_months WHERE state = 'closed'")
                .fetch_optional(&self.h.pool)
                .await
                .unwrap();
        if let Some(closed) = closed {
            let month = Month::of(closed).to_string();
            let sent = self.sending(&month, &self.today().to_string()).await;
            self.done(&month, "send", sent).await;
        }
        let month = self.months().await[0].month.to_string();
        self.done(&month, "close", json!({})).await;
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

    /// Every month since the Baseline: the stored ones as they were stored, then
    /// the open ones.
    pub async fn every_month(&self) -> Vec<MonthSeen> {
        let stored: Vec<(Date, Value)> = sqlx::query_as(
            "SELECT month, recap FROM recap_months WHERE state <> 'baseline' ORDER BY month",
        )
        .fetch_all(&self.h.pool)
        .await
        .unwrap();
        let mut months = Vec::new();
        for (month, recap) in stored {
            let content: MonthContent = serde_json::from_value(recap).unwrap();
            let rows = content.rows.into_iter().map(|row| (row.id, row.counts));
            months.push(MonthSeen {
                month: Month::of(month),
                rows: rows.collect(),
                people: self.stored_people(month).await,
            });
        }
        months.extend(self.months().await.into_iter().map(MonthSeen::from));
        months
    }

    async fn stored_people(&self, month: Date) -> BTreeMap<ResidentId, Counted> {
        let rows: Vec<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT resident_id, family_id, hamlet_id, sex, citizenship
             FROM recap_people WHERE month = $1",
        )
        .bind(month)
        .fetch_all(&self.h.pool)
        .await
        .unwrap();
        rows.into_iter().map(counted).collect()
    }

    /// The newest month closes with everyone who lives here now, in the Hamlet of
    /// their Family, and every month since the Baseline adds up, also the stored
    /// ones.
    pub async fn agrees(&self) {
        let months = self.every_month().await;
        let there: Vec<(Uuid, Uuid, Uuid, String, String)> = sqlx::query_as(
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
        let there: BTreeMap<ResidentId, Counted> = there.into_iter().map(counted).collect();
        assert_eq!(months.last().unwrap().people, there);
        assert_eq!(self.counted_apart(&months).await, balances(&months));
        assert_eq!(self.misplaced(&months).await, []);
        assert_eq!(self.undated().await, []);
        for month in &months {
            for row in month.rows.values() {
                for column in 0..4 {
                    let of = |four: &Four| columns(four)[column];
                    assert_eq!(
                        of(&row.opening.people) + of(&row.born) + of(&row.arrived)
                            - of(&row.died)
                            - of(&row.left),
                        of(&row.closing.people),
                        "{row:?}"
                    );
                }
            }
        }
        for pair in months.windows(2) {
            assert_eq!(pair[0].month.next(), pair[1].month);
            let closing = lived_in(&pair[0], |row| row.closing);
            assert_eq!(closing, lived_in(&pair[1], |row| row.opening));
        }
    }

    /// How many people and Families each Hamlet has at the end of each of
    /// `months`, counted without the recap: everyone where the last change up to
    /// then put them, and every Family where its last one did.
    async fn counted_apart(&self, months: &[MonthSeen]) -> Vec<BTreeMap<Uuid, (usize, usize)>> {
        let stored = self.stored().await;
        let mut counts = Vec::new();
        for month in months {
            let end = month.month.last_day();
            let mut families: BTreeMap<Uuid, Uuid> = stored.baseline.clone();
            for place in stored.places.iter().filter(|place| place.on <= end) {
                if place.active {
                    families.insert(place.resident, place.family);
                } else {
                    families.remove(&place.resident);
                }
            }
            let mut rts = stored.now.clone();
            // Back to where each was before its first change, then forward.
            for row in stored.rts.iter().rev() {
                row.before.map(|rt| rts.insert(row.family, rt));
            }
            for row in stored.rts.iter().filter(|row| row.on <= end) {
                rts.insert(row.family, row.after);
            }
            let mut there: BTreeMap<Uuid, (usize, BTreeSet<Uuid>)> = BTreeMap::new();
            for family in families.values() {
                let (people, families) = there.entry(stored.hamlets[&rts[family]]).or_default();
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

    /// Everyone whom one of `months` closes with in a Hamlet where their
    /// household never was while they were in it: the last day of that month, the
    /// person and the Hamlet. [`Self::counted_apart`] cannot see them, because it
    /// lets a Family take along whoever is in it on a date, as the recap does.
    pub async fn misplaced(&self, months: &[MonthSeen]) -> Vec<(Date, Uuid, Uuid)> {
        let stored = self.stored().await;
        let mut misplaced = Vec::new();
        for month in months {
            let end = month.month.last_day();
            for (ResidentId(resident), counted) in &month.people {
                if !stored.hamlets_of(*resident, end).contains(&counted.hamlet) {
                    misplaced.push((end, *resident, counted.hamlet));
                }
            }
        }
        misplaced
    }

    /// Everyone whose sex or citizenship differs from the last stored month
    /// without the date of a correction, and without the void of a return that
    /// wrote over it, which puts back what nobody corrected. The recap counts them
    /// all the same, so a write that forgets the date shows only here.
    pub async fn undated(&self) -> Vec<(Uuid, String)> {
        sqlx::query_as(
            "SELECT r.id, d.field
             FROM recap_people p
             JOIN residents r ON r.id = p.resident_id
             CROSS JOIN LATERAL (VALUES
                 ('sex', p.sex <> r.sex AND r.sex_corrected_on IS NULL),
                 ('citizenship', p.citizenship IS DISTINCT FROM r.citizenship
                                 AND r.citizenship_corrected_on IS NULL)
             ) d (field, differs)
             WHERE p.month = (SELECT max(month) FROM recap_months) AND d.differs
               AND NOT EXISTS (
                   SELECT 1 FROM population_change_residents o
                   JOIN population_changes c ON c.id = o.change_id
                   WHERE o.resident_id = r.id AND c.voided_at IS NOT NULL
                     AND jsonb_exists(o.overwritten, d.field))
             ORDER BY r.id, d.field",
        )
        .fetch_all(&self.h.pool)
        .await
        .unwrap()
    }

    /// The rows that say where everyone was since the Baseline.
    async fn stored(&self) -> Stored {
        let pool = &self.h.pool;
        let baseline: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT resident_id, family_id FROM recap_people
             WHERE month = (SELECT min(month) FROM recap_months)",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        let places = sqlx::query_as(concat!(
            steps!(),
            "SELECT s.seq, s.on, r.resident_id AS resident,
                    CASE WHEN s.void THEN COALESCE(r.family_before, r.family_after)
                         ELSE r.family_after END AS family,
                    COALESCE(CASE WHEN s.void THEN r.state_before
                                  ELSE r.state_after END = 'active', false) AS active
             FROM steps s JOIN population_change_residents r ON r.change_id = s.id
             WHERE (r.family_before, r.state_before)
                   IS DISTINCT FROM (r.family_after, r.state_after)
             ORDER BY s.seq"
        ))
        .fetch_all(pool)
        .await
        .unwrap();
        // The void of a new Family leaves it where it is, with nobody in it.
        let rts = sqlx::query_as(concat!(
            steps!(),
            "SELECT s.seq, s.on, f.family_id AS family,
                    CASE WHEN s.void THEN f.rt_after ELSE f.rt_before END AS before,
                    CASE WHEN s.void THEN COALESCE(f.rt_before, f.rt_after)
                         ELSE f.rt_after END AS after,
                    s.kind <> 'move' AND NOT s.void AS begins
             FROM steps s JOIN population_change_families f ON f.change_id = s.id
             ORDER BY s.seq"
        ))
        .fetch_all(pool)
        .await
        .unwrap();
        let now: Vec<(Uuid, Uuid)> = sqlx::query_as("SELECT id, rt_id FROM families")
            .fetch_all(pool)
            .await
            .unwrap();
        let hamlets: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT rt.id, rw.parent_id FROM region_units rt
             JOIN region_units rw ON rw.id = rt.parent_id WHERE rt.level = 'rt'",
        )
        .fetch_all(pool)
        .await
        .unwrap();
        Stored {
            baseline: baseline.into_iter().collect(),
            places,
            rts,
            now: now.into_iter().collect(),
            hamlets: hamlets.into_iter().collect(),
        }
    }

    /// What every table of the population holds, as a digest of each, and of the
    /// Audit Log.
    pub async fn digests(&self) -> BTreeMap<String, String> {
        let digests = [
            "population_state",
            "families",
            "residents",
            "rt_checks",
            "population_changes",
            "population_change_residents",
            "population_change_families",
            "recap_months",
            "recap_people",
            "recap_prints",
            STAYS_TABLE,
            AUDIT_LOG,
        ]
        .map(|table| {
            format!(
                "SELECT '{table}', md5(COALESCE(
                     string_agg(md5(t::text), '' ORDER BY md5(t::text)), '')) FROM {table} t"
            )
        });
        let digests: Vec<(String, String)> =
            sqlx::query_as(sqlx::AssertSqlSafe(digests.join(" UNION ALL ")))
                .fetch_all(&self.h.pool)
                .await
                .unwrap();
        digests.into_iter().collect()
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

/// Where everyone was, as the changes say it, each in the order in which it was
/// recorded.
struct Stored {
    /// The Family of everyone there then.
    baseline: BTreeMap<Uuid, Uuid>,
    places: Vec<PlaceRow>,
    rts: Vec<RtRow>,
    /// The RT of each Family today.
    now: BTreeMap<Uuid, Uuid>,
    /// Of each RT.
    hamlets: BTreeMap<Uuid, Uuid>,
}

/// Someone came to a Family, or left the Village out of it.
#[derive(sqlx::FromRow)]
struct PlaceRow {
    seq: i64,
    on: Date,
    resident: Uuid,
    family: Uuid,
    active: bool,
}

/// A Family came to an RT, or was used again where it was.
#[derive(sqlx::FromRow)]
struct RtRow {
    seq: i64,
    on: Date,
    family: Uuid,
    before: Option<Uuid>,
    after: Uuid,
    /// It is new or used again, so another household has it from then on.
    begins: bool,
}

impl Stored {
    /// Every Hamlet that the household had which `resident` was in at `end`,
    /// between their coming to it and their leaving it. Nobody is in one who had
    /// left by then.
    fn hamlets_of(&self, resident: Uuid, end: Date) -> BTreeSet<Uuid> {
        let mut places = self
            .places
            .iter()
            .filter(|place| place.resident == resident);
        // The dates of one person follow the order, so this is their last one.
        let came = places.clone().rfind(|place| place.on <= end);
        let there = match came {
            Some(came) => came.active.then_some((came.family, came.seq, came.on)),
            // The Baseline is before all of them.
            None => self
                .baseline
                .get(&resident)
                .map(|family| (*family, i64::MIN, Date::MIN)),
        };
        let Some((family, seq, from)) = there else {
            return BTreeSet::new();
        };
        let until = places
            .find(|place| came.is_none_or(|came| place.seq > came.seq))
            .map_or(Date::MAX, |left| left.on);

        let rows: Vec<&RtRow> = self.rts.iter().filter(|row| row.family == family).collect();
        let begun = rows.iter().rposition(|row| row.begins && row.seq <= seq);
        let mut rt = match (begun, rows.first()) {
            (Some(begun), _) => rows[begun].after,
            (None, Some(first)) => first.before.unwrap(),
            (None, None) => self.now[&family],
        };
        let mut had = BTreeSet::new();
        // What was recorded after the next household came moved only that one.
        let moves = rows.iter().skip(begun.map_or(0, |begun| begun + 1));
        for row in moves.take_while(|row| !row.begins) {
            if row.on > until {
                break;
            }
            if row.on > from {
                had.insert(self.hamlets[&rt]);
            }
            rt = row.after;
        }
        had.insert(self.hamlets[&rt]);
        had
    }
}

/// A month as it is counted, whether it is stored or open.
pub struct MonthSeen {
    pub month: Month,
    /// By Hamlet.
    pub rows: BTreeMap<Uuid, Counts>,
    /// Everyone at its end.
    pub people: BTreeMap<ResidentId, Counted>,
}

impl From<MonthRecap> for MonthSeen {
    fn from(recap: MonthRecap) -> Self {
        let rows = recap.rows.iter();
        Self {
            month: recap.month,
            rows: rows.map(|(id, row)| (*id, Counts::from(row))).collect(),
            people: recap.people,
        }
    }
}

/// Someone's id, Family, Hamlet, sex and citizenship as a query finds them.
fn counted(
    (id, family, hamlet, sex, citizenship): (Uuid, Uuid, Uuid, String, String),
) -> (ResidentId, Counted) {
    let counted = Counted {
        family: FamilyId(family),
        hamlet,
        sex: Sex::from_word(&sex).unwrap(),
        citizenship: Citizenship::from_word(&citizenship).unwrap(),
    };
    (ResidentId(id), counted)
}

/// How many people and Families each Hamlet closes each month with, as the recap
/// has it. One where nobody lives is left out.
fn balances(months: &[MonthSeen]) -> Vec<BTreeMap<Uuid, (usize, usize)>> {
    let closing = |month: &MonthSeen| {
        let rows = lived_in(month, |row| row.closing).into_iter();
        let sizes = rows.map(|(hamlet, balance)| {
            let people = usize::try_from(sum(&balance.people)).unwrap();
            let families = usize::try_from(balance.families).unwrap();
            (hamlet, (people, families))
        });
        sizes.collect()
    };
    months.iter().map(closing).collect()
}

/// The balances of the Hamlets where someone lives.
fn lived_in(month: &MonthSeen, of: impl Fn(&Counts) -> Balance) -> BTreeMap<Uuid, Balance> {
    let rows = month.rows.iter().map(|(hamlet, row)| (*hamlet, of(row)));
    rows.filter(|(_, balance)| *balance != Balance::default())
        .collect()
}

fn columns(four: &Four) -> [i64; 4] {
    [four.wna_l, four.wna_p, four.wni_l, four.wni_p]
}

fn sum(four: &Four) -> i64 {
    columns(four).iter().sum()
}

/// A Family as the form last read it: now.
pub async fn as_read(v: &Village, family: &Value) -> Value {
    let now = v.family(family).await;
    json!({"family": now["id"], "updated_at": now["updated_at"]})
}

/// Families go to an RT together.
pub async fn moving(v: &Village, families: &[&Value], rt: Uuid, on: &str) -> Value {
    let mut read = Vec::new();
    for family in families {
        read.push(as_read(v, family).await);
    }
    json!({"header": header(on), "families": read, "rt_id": rt})
}

/// `movers`, each with their new relationship, leave the Families `from` for a
/// new one at `rt`.
pub async fn founding(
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
pub async fn into_family(
    v: &Village,
    to: &Value,
    from: &[&Value],
    movers: &[(&Value, &str)],
    on: &str,
) -> Value {
    let target = json!({"existing": as_read(v, to).await});
    regroup(v, target, from, movers, on).await
}

pub async fn regroup(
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
pub async fn heads(v: &Village, family: &Value, head: &Value, others: Value) -> Value {
    let mut new_head = as_read(v, family).await;
    new_head["head"] = head.clone();
    new_head["relationships"] = others;
    new_head
}

/// Save `family` over what is stored, with its form changed.
pub async fn correct(v: &Village, family: &Value, edit: impl FnOnce(&mut Value)) -> Reply {
    let mut form = v.h.form(&v.admin, family).await;
    edit(&mut form);
    v.h.put(
        &format!("{FAMILIES}/{}", family.as_str().unwrap()),
        &v.admin,
        form.clone(),
    )
    .await
}

/// As [`correct`], which must succeed, and the recap agrees with it.
pub async fn corrected(v: &Village, family: &Value, edit: impl FnOnce(&mut Value)) -> Value {
    let reply = correct(v, family, edit).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    v.agrees().await;
    reply.body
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
