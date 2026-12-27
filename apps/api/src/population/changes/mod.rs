//! Dated changes after the lock (D-73, D-80): one write path for every kind. A
//! kind only says what it does ([`Dated`]); [`record`] does the rest. [`read`]
//! has how they are read again.
//!
//! Each change holds the row of [`state::begin_locked`] alone, so changes run
//! one at a time and nobody else writes a Family, a person or a number
//! meanwhile. It still locks the RT and then the Families, by id, as every
//! writer of them does.

use std::collections::{BTreeSet, HashMap};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    access::Mode,
    day,
    families::{
        FamilyFields, Member, ResidentState, StoredFamily, StoredMember,
        check::{ADDRESS_MAX, check_born_by, taken},
        family_not_found,
        store::{date_corrections, lock_all, read, record_resident, save_member, touch},
    },
    lists::Relationship,
    numbers::Number16,
    recap::ChangeKind,
    state,
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    content::iso_date,
    error::ProblemAbout,
    ids::{ChangeId, FamilyId, ResidentId, UserId},
    writes::invalid,
};

mod arrival;
mod birth;
mod death;
mod departure;
mod moves;
mod read;
mod regroup;

pub use arrival::{ArrivalFamily, ArrivalInput, record_arrival};
pub use birth::{BirthInput, record_birth};
pub use death::{DeathInput, record_death};
pub use departure::{DepartureInput, record_departure};
pub use moves::{MoveInput, record_move};
use read::detail;
pub use read::{
    ChangeDetail, ChangeFilter, ChangePage, ChangeSearch, ChangedFamily, ChangedPerson, get, search,
};
pub use regroup::{Mover, RegroupInput, RegroupTarget, record_regroup};

/// Where someone died, came from or went to.
const PLACE_MAX: usize = ADDRESS_MAX;

/// The moment a change is recorded.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub at: OffsetDateTime,
    /// The Village's date then.
    pub today: Date,
}

/// What every dated change says.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeHeader {
    /// The client makes it up once per form, so that a repeated save makes one
    /// change: the same id with the same content answers with what is there,
    /// with other content 409 `stale_write`.
    pub id: ChangeId,
    /// `YYYY-MM-DD`, not after today in the Village's time zone.
    #[serde(serialize_with = "iso_date", deserialize_with = "day")]
    #[schema(value_type = String, format = Date)]
    pub happened_on: Date,
    /// Someone was missing in the records, or should never have been there.
    #[serde(default)]
    pub record_correction: bool,
}

/// A Family that a change concerns, as the form last read it.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FamilyAsRead {
    pub family: FamilyId,
    /// `updated_at` of that Family, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a member is to the head of their Family from now on.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewRelationship {
    pub resident: ResidentId,
    pub relationship: Relationship,
}

/// Who heads a Family whose head goes while others stay, and what the others
/// are to them.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewHead {
    pub family: FamilyId,
    /// `updated_at` of that Family, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    pub head: ResidentId,
    /// Everyone else who stays, each once.
    pub relationships: Vec<NewRelationship>,
}

/// How recording a change ended.
#[derive(Debug)]
pub enum Recorded {
    New(ChangeDetail),
    /// The same save arrived before; the change it made then.
    Repeated(ChangeDetail),
}

/// Where someone stands. Who died or left stays with their last Family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct Standing {
    pub family: FamilyId,
    pub state: ResidentState,
    pub relationship: Relationship,
}

/// One kind of dated change, as it was sent.
trait Dated: Serialize {
    const KIND: ChangeKind;
    /// The Audit Entry's words, which name nobody (D-69).
    const SUMMARY: &'static str;

    fn header(&self) -> &ChangeHeader;

    /// What it does to whom. It locks the Families it concerns, refuses what is
    /// wrong, and writes nothing.
    async fn plan(self, conn: &mut PgConnection, today: Date) -> Result<Plan, ApiError>;
}

/// What a change does.
struct Plan {
    place: Option<String>,
    people: Vec<Step>,
    /// Those that are new, go to another RT or address, or are used again.
    families: Vec<FamilyStep>,
}

/// What a change does to one person.
struct Step {
    resident: ResidentId,
    /// With the place on the card. `None` for someone who is new.
    before: Option<(Standing, i16)>,
    after: Standing,
    position: i16,
    /// What the form says about someone who enters.
    entry: Option<Entry>,
}

struct Entry {
    /// The place in the form.
    index: usize,
    member: Member,
    /// What was recorded about someone who returns.
    before: Option<StoredMember>,
}

struct FamilyStep {
    id: FamilyId,
    /// `None` for one that is new.
    before: Option<FamilyFields>,
    after: FamilyFields,
}

impl Standing {
    fn of(family: FamilyId, member: &StoredMember) -> Self {
        Self {
            family,
            state: member.state,
            relationship: member.person.relationship,
        }
    }

    /// Whether they live in another Family than `other`, or one of the two not
    /// in the Village. Another relationship alone is no other place.
    fn is_elsewhere(self, other: Self) -> bool {
        (self.family, self.state) != (other.family, other.state)
    }
}

impl Step {
    /// A member of `family` who stays on its card.
    fn on_card(family: FamilyId, member: &StoredMember) -> Self {
        let standing = Standing::of(family, member);
        Self {
            resident: member.id,
            before: Some((standing, member.position)),
            after: standing,
            position: member.position,
            entry: None,
        }
    }

    /// They enter the Village, leave it, or change Family.
    fn moves(&self) -> bool {
        self.before
            .is_none_or(|(before, _)| before.is_elsewhere(self.after))
    }

    /// Their Family moves with them in it, and nothing changes for them.
    fn goes_along(&self) -> bool {
        self.before == Some((self.after, self.position))
    }

    /// The Family they are new in.
    fn enters(&self) -> Option<FamilyId> {
        (self.moves() && self.after.state == ResidentState::Active).then_some(self.after.family)
    }

    /// The fields that the form of a return wrote over, as they were. With a sex
    /// or citizenship goes the date of its correction before, which may be none.
    /// The relationship has a column of its own, and the NIK is the same: by it
    /// they were found.
    fn overwritten(&self) -> Option<Value> {
        let entry = self.entry.as_ref()?;
        let before = entry.before.as_ref()?;
        let mut fields: serde_json::Map<String, Value> =
            audit::diff(&before.person, &entry.member.person)
                .into_iter()
                .filter(|change| change.field != "relationship")
                .map(|change| (change.field, change.before))
                .collect();
        for (field, corrected_on, date) in [
            ("sex", "sex_corrected_on", before.sex_corrected_on),
            (
                "citizenship",
                "citizenship_corrected_on",
                before.citizenship_corrected_on,
            ),
        ] {
            if fields.contains_key(field) {
                let date = date.map(|date| date.to_string());
                fields.insert(corrected_on.to_owned(), date.into());
            }
        }
        (!fields.is_empty()).then_some(Value::Object(fields))
    }

    /// What is another in their own data, for the Audit Log. Someone new has
    /// nothing that changed.
    fn changes(&self) -> Vec<FieldChange> {
        let Some((before, _)) = self.before else {
            return Vec::new();
        };
        if let Some(entry) = &self.entry
            && let Some(before) = &entry.before
        {
            return before.person.changes(&entry.member.person);
        }
        if before.relationship == self.after.relationship {
            return Vec::new();
        }
        vec![FieldChange::personal(
            "relationship",
            before.relationship.as_str().into(),
            self.after.relationship.as_str().into(),
        )]
    }
}

/// Record a change, once.
///
/// # Errors
/// 409 `population_not_locked`, or `stale_write` when other content was saved
/// under the same id; 403 `resident_data_mode_mismatch`; 422
/// `event_date_future` or `event_date_too_early`; and what the kind refuses.
async fn record<C: Dated>(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: C,
    clock: Now,
) -> Result<Recorded, ApiError> {
    let header = *input.header();
    let digest = digest(C::KIND, &input)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_locked(&mut tx, mode).await?;
    let stored = sqlx::query_scalar!(
        "SELECT digest FROM population_changes WHERE id = $1",
        header.id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("looking for the same save")?;
    if let Some(stored) = stored {
        if stored != digest {
            return Err(ApiError::Conflict("stale_write"));
        }
        return Ok(Recorded::Repeated(detail(&mut tx, header.id).await?));
    }
    if header.happened_on > clock.today {
        return Err(ApiError::Unprocessable("event_date_future"));
    }
    let plan = input.plan(&mut tx, clock.today).await?;
    check_order(&mut tx, header.happened_on, &plan).await?;

    write_families(&mut tx, &plan.families).await?;
    write_people(&mut tx, &plan.people, clock.today).await?;
    write_change(&mut tx, actor, C::KIND, &header, &digest, &plan, clock.at).await?;
    let families: BTreeSet<Uuid> = plan
        .people
        .iter()
        .flat_map(|step| [step.before.map(|(before, _)| before), Some(step.after)])
        .flatten()
        .map(|standing| standing.family.0)
        .chain(plan.families.iter().map(|step| step.id.0))
        .collect();
    let families: Vec<FamilyId> = families.into_iter().map(FamilyId).collect();
    touch(&mut tx, &families).await?;
    state::mark_changed(&mut tx, clock.at).await?;
    write_audit(&mut tx, actor, header.id, C::SUMMARY, &plan.people).await?;
    let saved = detail(&mut tx, header.id).await?;
    tx.commit().await.context("committing the change")?;
    Ok(Recorded::New(saved))
}

/// What tells a repeated save from another one with the same id.
fn digest(kind: ChangeKind, input: &impl Serialize) -> anyhow::Result<Vec<u8>> {
    let content = serde_json::to_vec(&(kind, input)).context("serializing a change")?;
    Ok(Sha256::digest(content).to_vec())
}

/// The dates of what happened to one person, or to one Family, follow the order
/// in which it was recorded, because the recap replays them by it, and counts
/// whoever is in a Family where that was then:
///
/// - nobody's place changes before it last changed;
/// - nobody enters a Family before it came into being;
/// - a Family goes to another RT not before it came into being, last came to
///   another RT, or was last used again;
/// - one that nobody lives in any more is used again not before it last came to
///   another RT, and goes to another RT with that not before the last one left
///   it: the recap would still have the one who left in it and count them as
///   moved.
///
/// Whoever enters a Family that was used again is bound as the one who did that:
/// at an RT it had left by then it was the Family of others.
///
/// Otherwise an Internal Move does not bind who comes and goes, nor do they bind
/// it: the Family's people go along, so before its date they were where it was.
///
/// # Errors
/// 422 `event_date_too_early`, about the latest change that has to be before.
async fn check_order(
    conn: &mut PgConnection,
    happened_on: Date,
    plan: &Plan,
) -> Result<(), ApiError> {
    let changing: Vec<Uuid> = plan
        .people
        .iter()
        .filter(|step| step.moves())
        .map(|step| step.resident.0)
        .collect();
    let entered: Vec<Uuid> = plan
        .people
        .iter()
        .filter_map(|step| step.enters().map(|family| family.0))
        .collect();
    let (mut relocated, mut used_again) = (Vec::new(), Vec::new());
    for step in &plan.families {
        let Some(before) = &step.before else { continue };
        if before.rt_id != step.after.rt_id {
            relocated.push(step.id.0);
        }
        if entered.contains(&step.id.0) {
            used_again.push(step.id.0);
        }
    }
    let brought: Vec<Uuid> = used_again
        .iter()
        .copied()
        .filter(|family| relocated.contains(family))
        .collect();
    // A row about a Family that was there and did not move by itself says that
    // it was used again.
    let later = sqlx::query!(
        "SELECT c.id, c.happened_on
         FROM population_changes c
         WHERE c.voided_at IS NULL AND c.happened_on > $1 AND (
             EXISTS (
                 SELECT 1 FROM population_change_residents r
                 WHERE r.change_id = c.id
                   AND (r.family_before, r.state_before)
                       IS DISTINCT FROM (r.family_after, r.state_after)
                   AND (r.resident_id = ANY($2)
                        OR (r.family_before = ANY($3) AND r.state_before = $4))
             ) OR EXISTS (
                 SELECT 1 FROM population_change_families f
                 WHERE f.change_id = c.id
                   AND (f.family_id = ANY($5)
                        OR (f.created AND f.family_id = ANY($6))
                        OR (f.rt_before <> f.rt_after
                            AND (f.family_id = ANY($7)
                                 OR (f.family_id = ANY($6) AND EXISTS (
                                     SELECT 1 FROM population_change_families again
                                     JOIN population_changes a ON a.id = again.change_id
                                     WHERE again.family_id = f.family_id AND NOT again.created
                                       AND a.kind <> $8 AND a.voided_at IS NULL
                                       AND a.seq >= c.seq)))))
             ))
         ORDER BY c.happened_on DESC, c.seq DESC
         LIMIT 1",
        happened_on,
        &changing,
        &brought,
        ResidentState::Active.as_str(),
        &relocated,
        &entered,
        &used_again,
        ChangeKind::Move.as_str(),
    )
    .fetch_optional(conn)
    .await
    .context("looking for later changes")?;
    match later {
        None => Ok(()),
        Some(later) => {
            let refusal = ApiError::Unprocessable("event_date_too_early");
            Err(refusal.about(ProblemAbout {
                change_id: Some(ChangeId(later.id)),
                date: Some(later.happened_on),
                ..ProblemAbout::default()
            }))
        }
    }
}

async fn write_families(conn: &mut PgConnection, steps: &[FamilyStep]) -> Result<(), ApiError> {
    for step in steps {
        sqlx::query!(
            "INSERT INTO families (id, card_number, rt_id, address) VALUES ($1, $2, $3, $4)
             ON CONFLICT (id) DO UPDATE SET rt_id = excluded.rt_id, address = excluded.address",
            step.id.0,
            step.after.card_number.as_ref().map(Number16::as_str),
            step.after.rt_id.0,
            step.after.address,
        )
        .execute(&mut *conn)
        .await
        .map_err(|error| taken(error, 0))?;
    }
    Ok(())
}

async fn write_people(
    conn: &mut PgConnection,
    steps: &[Step],
    today: Date,
) -> Result<(), ApiError> {
    // The index on the head is checked row by row, so every head lets go of the
    // place before anyone takes it.
    let steps: Vec<&Step> = steps.iter().filter(|step| !step.goes_along()).collect();
    let known: Vec<Uuid> = steps
        .iter()
        .filter(|step| step.before.is_some())
        .map(|step| step.resident.0)
        .collect();
    sqlx::query!(
        "UPDATE residents SET relationship = 'other'
         WHERE id = ANY($1) AND relationship = 'head'",
        &known
    )
    .execute(&mut *conn)
    .await
    .context("freeing the heads")?;
    for step in steps {
        if step.before.is_some() {
            sqlx::query!(
                "UPDATE residents
                 SET family_id = $2, state = $3, relationship = $4, position = $5
                 WHERE id = $1",
                step.resident.0,
                step.after.family.0,
                step.after.state.as_str(),
                step.after.relationship.as_str(),
                step.position,
            )
            .execute(&mut *conn)
            .await
            .context("changing where someone stands")?;
        }
        if let Some(entry) = &step.entry {
            let family = step.after.family;
            save_member(conn, family, entry.index, step.position, &entry.member).await?;
            if let Some(before) = &entry.before {
                date_corrections(
                    conn,
                    step.resident,
                    &before.person,
                    &entry.member.person,
                    today,
                )
                .await?;
            }
        }
    }
    Ok(())
}

/// Write the change with everything a void needs to put back.
async fn write_change(
    conn: &mut PgConnection,
    actor: UserId,
    kind: ChangeKind,
    header: &ChangeHeader,
    digest: &[u8],
    plan: &Plan,
    now: OffsetDateTime,
) -> Result<(), ApiError> {
    sqlx::query!(
        "INSERT INTO population_changes
             (id, kind, happened_on, place, record_correction, digest, recorded_at, recorded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        header.id.0,
        kind.as_str(),
        header.happened_on,
        plan.place,
        header.record_correction,
        digest,
        now,
        actor.0,
    )
    .execute(&mut *conn)
    .await
    .context("saving the change")?;
    for step in &plan.people {
        let before = step.before.map(|(before, _)| before);
        sqlx::query!(
            "INSERT INTO population_change_residents
                 (change_id, resident_id, family_before, family_after, state_before, state_after,
                  relationship_before, relationship_after, position_before, overwritten)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            header.id.0,
            step.resident.0,
            before.map(|before| before.family.0),
            step.after.family.0,
            before.map(|before| before.state.as_str()),
            step.after.state.as_str(),
            before.map(|before| before.relationship.as_str()),
            step.after.relationship.as_str(),
            step.before.map(|(_, position)| position),
            step.overwritten(),
        )
        .execute(&mut *conn)
        .await
        .context("saving what changed for a person")?;
    }
    for step in &plan.families {
        let before = step.before.as_ref();
        sqlx::query!(
            "INSERT INTO population_change_families
                 (change_id, family_id, rt_before, rt_after, address_before, created)
             VALUES ($1, $2, $3, $4, $5, $6)",
            header.id.0,
            step.id.0,
            before.map(|before| before.rt_id.0),
            step.after.rt_id.0,
            before.and_then(|before| before.address.as_deref()),
            before.is_none(),
        )
        .execute(&mut *conn)
        .await
        .context("saving what changed for a family")?;
    }
    Ok(())
}

/// One entry for the change, which carries whoever it moved, and one for each
/// person whose own data is another now, so that nobody's history shows
/// someone else (D-69, D-94).
async fn write_audit(
    conn: &mut PgConnection,
    actor: UserId,
    id: ChangeId,
    summary: &str,
    steps: &[Step],
) -> Result<(), ApiError> {
    let moved: Vec<ResidentId> = steps
        .iter()
        .filter(|step| step.moves() || step.goes_along())
        .map(|step| step.resident)
        .collect();
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: "population_change",
            object_id: id.0.to_string(),
            summary: summary.to_owned(),
            changes: Vec::new(),
            residents: &moved,
        },
    )
    .await?;
    for step in steps {
        let changes = step.changes();
        if !changes.is_empty() {
            let action = AuditAction::Update;
            record_resident(
                conn,
                actor,
                action,
                step.resident,
                "Updated resident",
                changes,
            )
            .await?;
        }
    }
    Ok(())
}

/// A Family as the form last read it, locked.
///
/// # Errors
/// As [`lock_all_as_read`].
async fn lock_as_read(
    conn: &mut PgConnection,
    family: FamilyId,
    updated_at: OffsetDateTime,
) -> Result<StoredFamily, ApiError> {
    let one = [FamilyAsRead { family, updated_at }];
    let family = lock_all_as_read(conn, &one).await?.pop();
    family.ok_or_else(family_not_found)
}

/// Families as the form last read them, locked, in the order given.
///
/// # Errors
/// 404 `family_not_found`; 409 `stale_write`, about those that changed since.
async fn lock_all_as_read(
    conn: &mut PgConnection,
    families: &[FamilyAsRead],
) -> Result<Vec<StoredFamily>, ApiError> {
    let ids: Vec<FamilyId> = families.iter().map(|one| one.family).collect();
    lock_all(conn, &ids).await?;
    let mut stored = Vec::with_capacity(families.len());
    for id in ids {
        stored.push(read(conn, id).await?.ok_or_else(family_not_found)?);
    }
    let changed: Vec<FamilyId> = stored
        .iter()
        .zip(families)
        .filter(|(stored, one)| stored.updated_at != one.updated_at)
        .map(|(stored, _)| stored.id)
        .collect();
    if changed.is_empty() {
        Ok(stored)
    } else {
        Err(about_families(ApiError::Conflict("stale_write"), changed))
    }
}

fn about_families(refusal: ApiError, family_ids: Vec<FamilyId>) -> ApiError {
    refusal.about(ProblemAbout {
        family_ids,
        ..ProblemAbout::default()
    })
}

/// What becomes of a Family that people enter. One that nobody lives in any more
/// is used again where it is, which [`check_order`] has to know of later.
fn used_again(family: &StoredFamily) -> Option<FamilyStep> {
    let empty = !family.members.iter().any(StoredMember::is_active);
    empty.then(|| FamilyStep {
        id: family.id,
        before: Some(family.card.clone()),
        after: family.card.clone(),
    })
}

/// Take active members out of the Village on a date, into `state`. When the head
/// goes and others stay, `new_head` says who follows.
///
/// # Errors
/// As [`stay`].
fn leave(
    family: &StoredFamily,
    leaving: &[ResidentId],
    (state, happened_on): (ResidentState, Date),
    new_head: Option<&NewHead>,
    errors: &mut Vec<FieldError>,
) -> Result<Vec<Step>, ApiError> {
    let going: Vec<&StoredMember> = family
        .members
        .iter()
        .filter(|member| member.is_active() && leaving.contains(&member.id))
        .collect();
    check_born_by(&going, happened_on, errors);
    let mut steps: Vec<Step> = going
        .iter()
        .map(|member| {
            let mut step = Step::on_card(family.id, member);
            step.after.state = state;
            step
        })
        .collect();
    let new_head = new_head.map(|new_head| ("new_head".to_owned(), new_head));
    steps.extend(stay(family, leaving, new_head, errors)?);
    Ok(steps)
}

/// What changes for those who stay in a Family that `leaving` go from. When its
/// head is among these, the new head says who follows; it comes with the field
/// of the form it is in.
///
/// # Errors
/// 422 `new_head_needed`, about the Family; 409 `stale_write` when the new head
/// was chosen in an older copy of it. What is wrong in the form goes to
/// `errors`.
fn stay(
    family: &StoredFamily,
    leaving: &[ResidentId],
    new_head: Option<(String, &NewHead)>,
    errors: &mut Vec<FieldError>,
) -> Result<Vec<Step>, ApiError> {
    let (going, staying): (Vec<&StoredMember>, Vec<&StoredMember>) = family
        .members
        .iter()
        .filter(|member| member.is_active())
        .partition(|member| leaving.contains(&member.id));
    let head_goes = going.iter().any(|member| member.is_active_head());
    match (head_goes && !staying.is_empty(), new_head) {
        (true, None) => {
            let refusal = ApiError::Unprocessable("new_head_needed");
            Err(about_families(refusal, vec![family.id]))
        }
        (true, Some((field, new_head))) => follow(family, &staying, &field, new_head, errors),
        (false, Some((field, _))) => {
            errors.push(invalid(&field, "invalid"));
            Ok(Vec::new())
        }
        (false, None) => Ok(Vec::new()),
    }
}

/// Give those who stay their new head, and what they are to them. Whoever
/// keeps their relationship is left out.
///
/// # Errors
/// As [`stay`].
fn follow(
    family: &StoredFamily,
    staying: &[&StoredMember],
    field: &str,
    new_head: &NewHead,
    errors: &mut Vec<FieldError>,
) -> Result<Vec<Step>, ApiError> {
    let mut wrong = |part: &str, code: &str| {
        errors.push(invalid(&format!("{field}.{part}"), code));
    };
    if new_head.family != family.id {
        wrong("family", "invalid");
        return Ok(Vec::new());
    }
    if new_head.updated_at != family.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    if staying.iter().all(|member| member.id != new_head.head) {
        wrong("head", "invalid");
        return Ok(Vec::new());
    }
    let mut relationships = HashMap::new();
    for one in &new_head.relationships {
        let stays = staying.iter().any(|member| member.id == one.resident);
        if one.relationship == Relationship::Head {
            wrong("relationships", "head_twice");
        } else if !stays
            || one.resident == new_head.head
            || relationships
                .insert(one.resident, one.relationship)
                .is_some()
        {
            wrong("relationships", "invalid");
        }
    }
    relationships.insert(new_head.head, Relationship::Head);
    if relationships.len() < staying.len() {
        wrong("relationships", "required");
    }
    Ok(staying
        .iter()
        .filter_map(|member| {
            let relationship = *relationships.get(&member.id)?;
            let mut step = Step::on_card(family.id, member);
            step.after.relationship = relationship;
            (relationship != member.person.relationship).then_some(step)
        })
        .collect())
}

/// Put people into `family`, after everyone on its card, in the order of the
/// form. `returning` are those of them who were recorded before, with the
/// Family they are in.
fn enter(
    family: FamilyId,
    stored: &[StoredMember],
    entering: Vec<Member>,
    returning: &HashMap<ResidentId, (FamilyId, StoredMember)>,
) -> Vec<Step> {
    let last = stored.iter().map(|member| member.position).max();
    entering
        .into_iter()
        .enumerate()
        .zip(last.unwrap_or(0) + 1..)
        .map(|((index, mut member), position)| {
            let resident = member.id.unwrap_or_else(|| ResidentId(Uuid::new_v4()));
            member.id = Some(resident);
            let before = returning.get(&resident);
            Step {
                resident,
                before: before
                    .map(|(family, stored)| (Standing::of(*family, stored), stored.position)),
                after: Standing {
                    family,
                    state: ResidentState::Active,
                    relationship: member.person.relationship,
                },
                position,
                entry: Some(Entry {
                    index,
                    before: before.map(|(_, stored)| stored.clone()),
                    member,
                }),
            }
        })
        .collect()
}
