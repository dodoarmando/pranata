//! The lock of the Baseline (D-78): what still stands in its way, the lock,
//! and its undo. The Baseline is stored as the month before the first one that
//! is recapped, so that this month opens with it like every later one with the
//! month before.

use std::collections::{BTreeMap, HashMap};

use anyhow::Context;
use serde::{Deserialize, Deserializer, Serialize, Serializer, ser::SerializeSeq};
use sqlx::{PgConnection, PgPool};
use time::{Date, Duration, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    Counted, FamilyRef, Place,
    access::Mode,
    families::snapshot,
    figures::figures,
    lists::{Citizenship, Sex},
    state,
};
use crate::{
    ApiError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{FamilyId, ResidentId, UserId},
};

/// What is wrong with the data. The first five block the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LockProblemKind {
    NobodyRecorded,
    RtNotChecked,
    NoHead,
    BirthDateMissing,
    CitizenshipMissing,
    /// A Family of the RT was added, changed or removed after the tick.
    ChangedSinceCheck,
    NikMissing,
}

/// One line of what is wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LockProblem {
    pub kind: LockProblemKind,
    /// `null` for `nobody_recorded`, which is about no place.
    pub place: Option<Place>,
    /// `null` for `nobody_recorded`, `rt_not_checked` and
    /// `changed_since_check`, which are about no single Family.
    pub family: Option<FamilyRef>,
    /// How many it concerns: Families for `rt_not_checked` and `no_head`;
    /// Families that are still there for `changed_since_check`, so 0 when one
    /// was only removed; otherwise people.
    pub count: i64,
}

/// Whether the data can be locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LockCheck {
    /// The lock is refused while there is one. By place.
    pub blocking: Vec<LockProblem>,
    /// Worth a look, but no obstacle. By place.
    pub warnings: Vec<LockProblem>,
    /// How many live in the Village.
    pub people: i64,
    /// Those with someone living in the Village.
    pub families: i64,
    /// What the first recapped month can be: this one or the next, each by its
    /// first day.
    #[serde(serialize_with = "iso_dates")]
    #[schema(value_type = Vec<String>, format = Date, min_items = 2, max_items = 2)]
    pub first_months: [Date; 2],
}

/// What the User chooses.
#[derive(Debug, Clone, Copy, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LockInput {
    /// One of the `first_months` of the check.
    #[serde(deserialize_with = "day")]
    #[schema(value_type = String, format = Date)]
    pub first_month: Date,
}

fn iso(date: Date) -> String {
    date.format(&Iso8601::DATE).unwrap_or_default()
}

// serde's `serialize_with` hands over a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn iso_dates<S: Serializer>(dates: &[Date; 2], serializer: S) -> Result<S::Ok, S::Error> {
    let mut list = serializer.serialize_seq(Some(dates.len()))?;
    for date in dates {
        list.serialize_element(&iso(*date))?;
    }
    list.end()
}

fn day<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
    let text = String::deserialize(deserializer)?;
    Date::parse(&text, &Iso8601::DATE).map_err(serde::de::Error::custom)
}

/// The first day of the month `date` is in.
fn month_of(date: Date) -> Date {
    date - Duration::days(i64::from(date.day()) - 1)
}

/// The month `today` is in and the next, each by its first day.
fn first_months(today: Date) -> [Date; 2] {
    let this = month_of(today);
    // 31 days after the first of a month is always in the next one.
    [this, month_of(this + Duration::days(31))]
}

/// What stands in the way of the lock, as it is now. `today` is the Village's
/// date.
///
/// # Errors
/// Fails when a query fails.
pub async fn check(db: &PgPool, today: Date) -> Result<LockCheck, ApiError> {
    let mut tx = snapshot(db).await?;
    Ok(check_in(&mut tx, today).await?)
}

/// A Family of which something is not recorded, and of how many members.
struct Lacking {
    id: Uuid,
    rt_id: Uuid,
    head_name: Option<String>,
    no_birth_date: i64,
    no_citizenship: i64,
    no_nik: i64,
}

impl Lacking {
    /// What of it blocks the lock, and what only warns.
    fn problems(self, place: &Place) -> (Vec<LockProblem>, Option<LockProblem>) {
        let no_head = i64::from(self.head_name.is_none());
        let family = FamilyRef {
            id: FamilyId(self.id),
            head_name: self.head_name,
            place: place.clone(),
        };
        let problem = |(kind, count)| {
            (count > 0).then(|| LockProblem {
                kind,
                place: Some(place.clone()),
                family: Some(family.clone()),
                count,
            })
        };
        let blocking = [
            (LockProblemKind::NoHead, no_head),
            (LockProblemKind::BirthDateMissing, self.no_birth_date),
            (LockProblemKind::CitizenshipMissing, self.no_citizenship),
        ];
        (
            blocking.into_iter().filter_map(problem).collect(),
            problem((LockProblemKind::NikMissing, self.no_nik)),
        )
    }
}

/// The Families of which something is not recorded, by RT and then head's
/// name.
async fn lacking(conn: &mut PgConnection) -> anyhow::Result<HashMap<Uuid, Vec<Lacking>>> {
    let families = sqlx::query_as!(
        Lacking,
        r#"SELECT f.id, f.rt_id,
                  max(r.name) FILTER (WHERE r.relationship = 'head') AS head_name,
                  count(*) FILTER (WHERE r.birth_date IS NULL) AS "no_birth_date!",
                  count(*) FILTER (WHERE r.citizenship IS NULL) AS "no_citizenship!",
                  count(*) FILTER (WHERE r.nik IS NULL) AS "no_nik!"
           FROM families f
           JOIN residents r ON r.family_id = f.id AND r.state = 'active'
           GROUP BY f.id
           HAVING NOT bool_or(r.relationship = 'head')
               OR bool_or(r.birth_date IS NULL OR r.citizenship IS NULL OR r.nik IS NULL)
           ORDER BY lower(max(r.name) FILTER (WHERE r.relationship = 'head')), f.id"#
    )
    .fetch_all(conn)
    .await
    .context("reading the families that lack something")?;
    let mut by_rt: HashMap<Uuid, Vec<Lacking>> = HashMap::new();
    for family in families {
        by_rt.entry(family.rt_id).or_default().push(family);
    }
    Ok(by_rt)
}

/// As [`check`], in the caller's transaction.
async fn check_in(conn: &mut PgConnection, today: Date) -> anyhow::Result<LockCheck> {
    // An RT counts whether it is active or not: whoever lives there would be
    // part of the Baseline.
    let rts = sqlx::query!(
        r#"SELECT rt.id AS rt_id, rt.number AS "rt!", rw.id AS "rw_id?",
                  rw.number AS "rw?", h.id AS hamlet_id, h.name AS "hamlet!",
                  count(*) AS "people!", count(DISTINCT f.id) AS "families!",
                  count(DISTINCT f.id) FILTER (WHERE f.updated_at > c.checked_at)
                      AS "changed_families!",
                  c.rt_id IS NOT NULL AS "checked!", c.changed_at IS NOT NULL AS "changed!"
           FROM families f
           JOIN residents r ON r.family_id = f.id AND r.state = 'active'
           JOIN region_units rt ON rt.id = f.rt_id
           LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
           JOIN region_units h ON h.id = COALESCE(rw.parent_id, rt.parent_id)
           LEFT JOIN rt_checks c ON c.rt_id = rt.id
           GROUP BY rt.id, rw.id, h.id, c.rt_id
           ORDER BY h.position, h.id, rw.number, rt.number"#
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the RTs with families")?;
    let mut lacking = lacking(conn).await?;

    let mut check = LockCheck {
        blocking: Vec::new(),
        warnings: Vec::new(),
        people: rts.iter().map(|rt| rt.people).sum(),
        families: rts.iter().map(|rt| rt.families).sum(),
        first_months: first_months(today),
    };
    if check.people == 0 {
        check.blocking.push(LockProblem {
            kind: LockProblemKind::NobodyRecorded,
            place: None,
            family: None,
            count: 0,
        });
    }
    for rt in rts {
        let place = Place {
            rt_id: rt.rt_id,
            rt: rt.rt,
            rw_id: rt.rw_id,
            rw: rt.rw,
            hamlet_id: rt.hamlet_id,
            hamlet: rt.hamlet,
        };
        let of_rt = |kind, count| LockProblem {
            kind,
            place: Some(place.clone()),
            family: None,
            count,
        };
        if !rt.checked {
            check
                .blocking
                .push(of_rt(LockProblemKind::RtNotChecked, rt.families));
        } else if rt.changed {
            check.warnings.push(of_rt(
                LockProblemKind::ChangedSinceCheck,
                rt.changed_families,
            ));
        }
        for family in lacking.remove(&rt.rt_id).unwrap_or_default() {
            let (blocking, warning) = family.problems(&place);
            check.blocking.extend(blocking);
            check.warnings.extend(warning);
        }
    }
    Ok(check)
}

/// Everyone who lives in the Village now.
async fn residents_now(conn: &mut PgConnection) -> anyhow::Result<BTreeMap<ResidentId, Counted>> {
    sqlx::query!(
        r#"SELECT r.id, r.family_id, r.sex, r.citizenship,
                  COALESCE(rw.parent_id, rt.parent_id) AS "hamlet_id!"
           FROM residents r
           JOIN families f ON f.id = r.family_id
           JOIN region_units rt ON rt.id = f.rt_id
           LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
           WHERE r.state = 'active'"#
    )
    .fetch_all(conn)
    .await
    .context("reading everyone in the Village")?
    .into_iter()
    .map(|row| {
        let citizenship = row.citizenship.as_deref().and_then(Citizenship::from_word);
        Ok((
            ResidentId(row.id),
            Counted {
                family: FamilyId(row.family_id),
                hamlet: row.hamlet_id,
                sex: Sex::from_word(&row.sex).context("unknown stored sex")?,
                citizenship: citizenship.context("unknown stored citizenship")?,
            },
        ))
    })
    .collect()
}

/// Lock the data: from now on it is the Baseline. `today` is the Village's
/// date.
///
/// # Errors
/// 422 `first_month_invalid` unless it is this month or the next; 409
/// `population_locked`, or `baseline_not_ready` while [`check`] finds something
/// that blocks; 403 `resident_data_mode_mismatch`.
pub async fn lock(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: LockInput,
    now: OffsetDateTime,
    today: Date,
) -> Result<(), ApiError> {
    let first = input.first_month;
    if !first_months(today).contains(&first) {
        return Err(ApiError::Unprocessable("first_month_invalid"));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    // An `UPDATE` would find nothing before the first write is committed. This
    // waits for that one too, and for every other write that still runs.
    let held = sqlx::query!(
        r#"INSERT INTO population_state (mode) VALUES ($1)
           ON CONFLICT (id) DO UPDATE SET id = population_state.id
           RETURNING mode, locked_at IS NOT NULL AS "locked!""#,
        mode.as_str()
    )
    .fetch_one(&mut *tx)
    .await
    .context("holding the state")?;
    if held.mode != mode.as_str() {
        return Err(ApiError::Forbidden("resident_data_mode_mismatch"));
    }
    if held.locked {
        return Err(ApiError::Conflict("population_locked"));
    }
    if !check_in(&mut tx, today).await?.blocking.is_empty() {
        return Err(ApiError::Conflict("baseline_not_ready"));
    }

    let people = residents_now(&mut tx).await?;
    let month = month_of(first - Duration::days(1));
    store(&mut tx, actor, month, &people, now, today).await?;
    sqlx::query!(
        "UPDATE population_state SET locked_at = $1, locked_by = $2, first_month = $3",
        now,
        actor.0,
        first,
    )
    .execute(&mut *tx)
    .await
    .context("locking the Baseline")?;
    let chosen = FieldChange::plain("first_month", serde_json::Value::Null, iso(first).into());
    record(&mut tx, actor, "Locked the Baseline", vec![chosen]).await?;
    tx.commit().await.context("committing the lock")?;
    Ok(())
}

/// Store the Baseline: its people, and the public figures of `today`.
async fn store(
    conn: &mut PgConnection,
    actor: UserId,
    month: Date,
    people: &BTreeMap<ResidentId, Counted>,
    now: OffsetDateTime,
    today: Date,
) -> anyhow::Result<()> {
    let figures = figures(conn, people, today).await?;
    sqlx::query!(
        "INSERT INTO recap_months (month, state, figures, stored_at, stored_by)
         VALUES ($1, 'baseline', $2, $3, $4)",
        month,
        serde_json::to_value(figures).context("serializing the figures")?,
        now,
        actor.0,
    )
    .execute(&mut *conn)
    .await
    .context("storing the Baseline")?;
    let residents: Vec<Uuid> = people.keys().map(|id| id.0).collect();
    let families: Vec<Uuid> = people.values().map(|person| person.family.0).collect();
    let hamlets: Vec<Uuid> = people.values().map(|person| person.hamlet).collect();
    let sexes: Vec<&str> = people.values().map(|person| person.sex.as_str()).collect();
    let citizenships: Vec<&str> = people
        .values()
        .map(|person| person.citizenship.as_str())
        .collect();
    sqlx::query!(
        "INSERT INTO recap_people (month, resident_id, family_id, hamlet_id, sex, citizenship)
         SELECT $1, * FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::text[], $6::text[])",
        month,
        &residents,
        &families,
        &hamlets,
        &sexes as &[&str],
        &citizenships as &[&str],
    )
    .execute(conn)
    .await
    .context("storing the people of the Baseline")?;
    Ok(())
}

/// Undo the lock, as if it had never been.
///
/// # Errors
/// 409 `population_not_locked`, or `baseline_in_use` once something was
/// recorded or a month was stored after the lock; 403
/// `resident_data_mode_mismatch`.
pub async fn undo(db: &PgPool, actor: UserId, mode: Mode) -> Result<(), ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let lock = state::begin_locked(&mut tx, mode).await?;
    let opened = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM recap_months WHERE state <> 'baseline') AS "opened!""#
    )
    .fetch_one(&mut *tx)
    .await
    .context("looking for later months")?;
    if lock.first_change_at.is_some() || opened {
        return Err(ApiError::Conflict("baseline_in_use"));
    }
    // First the lock: while it stands, the database keeps the Baseline.
    sqlx::query!(
        "UPDATE population_state SET locked_at = NULL, locked_by = NULL, first_month = NULL"
    )
    .execute(&mut *tx)
    .await
    .context("undoing the lock")?;
    sqlx::query!("DELETE FROM recap_people")
        .execute(&mut *tx)
        .await
        .context("deleting the people of the Baseline")?;
    sqlx::query!("DELETE FROM recap_months")
        .execute(&mut *tx)
        .await
        .context("deleting the Baseline")?;
    let chosen = FieldChange::plain(
        "first_month",
        iso(lock.first_month).into(),
        serde_json::Value::Null,
    );
    record(&mut tx, actor, "Unlocked the Baseline", vec![chosen]).await?;
    tx.commit().await.context("committing the undo")?;
    Ok(())
}

/// Append an entry about the lock. It concerns everyone, so it names nobody.
async fn record(
    conn: &mut PgConnection,
    actor: UserId,
    summary: &str,
    changes: Vec<FieldChange>,
) -> anyhow::Result<()> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "baseline",
            object_id: "1".to_owned(),
            summary: summary.to_owned(),
            changes,
            residents: &[],
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use time::macros::date;

    use super::*;

    #[test]
    fn the_next_month_follows_the_calendar() {
        for (today, expected) in [
            (
                date!(2026 - 01 - 31),
                [date!(2026 - 01 - 01), date!(2026 - 02 - 01)],
            ),
            (
                date!(2028 - 02 - 29),
                [date!(2028 - 02 - 01), date!(2028 - 03 - 01)],
            ),
            (
                date!(2026 - 12 - 01),
                [date!(2026 - 12 - 01), date!(2027 - 01 - 01)],
            ),
        ] {
            assert_eq!(first_months(today), expected, "{today}");
        }
    }
}
