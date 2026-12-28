//! The void of a change that was wrong (D-73, D-80): with a reason and the newest
//! first, it puts back what the change did to everyone. The change itself is
//! kept.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use anyhow::Context;
use serde::Deserialize;
use sqlx::{PgConnection, PgPool};
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ChangeDetail, NewRelationship, Now, Standing, Step, audit_change, detail, write_people,
};
use crate::{
    ApiError, FieldError,
    audit::{AuditAction, FieldChange},
    error::ProblemAbout,
    ids::{ChangeId, FamilyId, RegionUnitId, ResidentId, UserId},
    population::{
        access::Mode,
        families::{
            Person, ResidentState, StoredFamily, StoredMember,
            check::{MEMBERS_MAX, check_rt, free_text, valid},
            store::{apart, lock_all, read, record_family, record_resident, touch},
        },
        lists::Relationship,
        recap::ChangeKind,
        state,
    },
    writes::invalid,
};

const REASON_MAX: usize = 500;

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VoidInput {
    /// 1 to 500 characters. It may hold no NIK or family card number, and shows
    /// only with the change.
    pub reason: String,
    /// Only after 409 `relationships_needed`: what each of the people it is
    /// about is from now on, one head in each Family.
    #[serde(default)]
    pub relationships: Vec<NewRelationship>,
}

/// Void a change: everyone and every Family is as before it. Whoever was never
/// recorded before is kept without a NIK and shows nowhere any more.
///
/// # Errors
/// 404 `change_not_found`; 409 `population_not_locked`, `already_voided`,
/// `newer_change`, about the one that has to be voided first, or
/// `relationships_needed`, about those who would live in a Family without one
/// head; 422 `validation_failed`; 403 `resident_data_mode_mismatch`.
pub async fn void_change(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    id: ChangeId,
    input: VoidInput,
    clock: Now,
) -> Result<ChangeDetail, ApiError> {
    let mut errors = Vec::new();
    let reason = free_text("reason", Some(input.reason), REASON_MAX, &mut errors);
    if reason.is_none() {
        errors.push(invalid("reason", "required"));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    // Nobody else writes a Family or a person while this holds the lock, so they
    // are read before their rows are locked, which has to follow the RTs.
    state::begin_locked(&mut tx, mode).await?;
    let change = standing(&mut tx, id).await?;
    let ids = change.concerned();
    let families = read_all(&mut tx, &ids).await?;
    refuse_newer(&mut tx, &change, &families).await?;
    for rt in change.returned_to(&families) {
        check_rt(&mut tx, rt, &mut errors).await?;
    }
    let mut steps = change.back(&families)?;
    check_fits(&steps, &mut errors);
    valid(errors)?;
    lock_all(&mut tx, &ids).await?;

    settle_heads(&mut steps, &input.relationships)?;
    make_room(&mut steps);
    write_people(&mut tx, &steps, clock.today).await?;
    put_data_back(&mut tx, id).await?;
    put_families_back(&mut tx, id).await?;
    sqlx::query!(
        "UPDATE population_changes
         SET voided_at = $2, voided_by = $3, void_reason = $4,
             void_seq = nextval('population_change_seq')
         WHERE id = $1",
        id.0,
        clock.at,
        actor.0,
        reason,
    )
    .execute(&mut *tx)
    .await
    .context("voiding the change")?;
    touch(&mut tx, &ids).await?;
    let now = read_all(&mut tx, &ids).await?;
    compare_niks(&mut tx, &now).await?;
    write_audit(&mut tx, actor, &change, &steps, (&families, &now)).await?;
    let saved = detail(&mut tx, id).await?;
    tx.commit().await.context("committing the void")?;
    Ok(saved)
}

/// The change to void, with what it did.
struct Voided {
    id: ChangeId,
    seq: i64,
    kind: ChangeKind,
    people: Vec<VoidedPerson>,
    families: Vec<VoidedFamily>,
}

struct VoidedPerson {
    id: ResidentId,
    /// With the place on the card. `None` for someone it recorded.
    before: Option<(Standing, i16)>,
    after: Standing,
}

/// One that it created, brought to another RT, or that was used again.
struct VoidedFamily {
    id: FamilyId,
    /// `None` for one it created.
    rt_before: Option<Uuid>,
}

impl VoidedPerson {
    /// The Family they were an active member of and return to.
    fn returns_to(&self) -> Option<FamilyId> {
        let (before, _) = self.before?;
        let was_there = before.state == ResidentState::Active;
        (was_there && before.is_elsewhere(self.after)).then_some(before.family)
    }

    /// The Family they entered, and go from again.
    fn entered(&self) -> Option<FamilyId> {
        let is_new = self
            .before
            .is_none_or(|(before, _)| before.is_elsewhere(self.after));
        (is_new && self.after.state == ResidentState::Active).then_some(self.after.family)
    }
}

impl Voided {
    /// Every Family someone was in before or after it, or that it changed.
    fn concerned(&self) -> Vec<FamilyId> {
        let standings = self.people.iter().flat_map(|person| {
            let before = person.before.map(|(before, _)| before.family.0);
            before.into_iter().chain([person.after.family.0])
        });
        let changed = self.families.iter().map(|family| family.id.0);
        let ids: BTreeSet<Uuid> = standings.chain(changed).collect();
        ids.into_iter().map(FamilyId).collect()
    }

    /// The RTs where people live again after the void, and did not before it.
    fn returned_to(&self, families: &[StoredFamily]) -> Vec<RegionUnitId> {
        let rts: BTreeSet<Uuid> = if self.kind == ChangeKind::Move {
            let moved = self.families.iter();
            moved.filter_map(|family| family.rt_before).collect()
        } else {
            let returned = self.people.iter().filter_map(VoidedPerson::returns_to);
            returned
                .filter_map(|id| families.iter().find(|family| family.id == id))
                .map(|family| family.card.rt_id.0)
                .collect()
        };
        rts.into_iter().map(RegionUnitId).collect()
    }

    /// Everyone in `families`, with what the void does to them.
    fn back(&self, families: &[StoredFamily]) -> Result<Vec<Step>, ApiError> {
        let mut steps: Vec<Step> = members(families)
            .map(|(family, member)| Step::on_card(family, member))
            .collect();
        for person in &self.people {
            let unchanged = person
                .before
                .is_some_and(|(before, _)| before == person.after);
            // Whoever only went along goes back with the Family, if they are
            // still in it.
            if !unchanged {
                let step = steps.iter_mut().find(|step| step.resident == person.id);
                person.put_back(step.context("nobody is where a change put them")?);
            }
        }
        Ok(steps)
    }
}

impl VoidedPerson {
    /// Back to where they were. Someone whom the change recorded was never here,
    /// which is told as having left: a state of its own would not be read by the
    /// release before (D-50).
    fn put_back(&self, step: &mut Step) {
        let Some((before, position)) = self.before else {
            step.after.state = ResidentState::Left;
            return;
        };
        let stayed = before.family == self.after.family && before.state == ResidentState::Active;
        // Only a correction can have changed either since, and in the same Family
        // it still holds. What a return wrote goes, whatever was made of it.
        let corrected = stayed && step.after.relationship != self.after.relationship;
        let relationship = if corrected {
            step.after.relationship
        } else {
            before.relationship
        };
        step.after = Standing {
            relationship,
            ..before
        };
        if !stayed {
            step.position = position;
        }
    }
}

/// The change to void.
///
/// # Errors
/// 404 `change_not_found`; 409 `already_voided`.
async fn standing(conn: &mut PgConnection, id: ChangeId) -> Result<Voided, ApiError> {
    let change = sqlx::query!(
        r#"SELECT seq, kind, voided_at IS NOT NULL AS "voided!"
           FROM population_changes WHERE id = $1"#,
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the change")?
    .ok_or(ApiError::NotFound("change_not_found"))?;
    if change.voided {
        return Err(ApiError::Conflict("already_voided"));
    }
    let people = sqlx::query!(
        "SELECT resident_id, family_before, family_after, state_before, state_after,
                relationship_before, relationship_after, position_before
         FROM population_change_residents WHERE change_id = $1",
        id.0
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading what changed for people")?
    .into_iter()
    .map(|row| {
        let before = Standing::before(
            row.family_before,
            row.state_before.as_deref(),
            row.relationship_before.as_deref(),
        )?;
        Ok(VoidedPerson {
            id: ResidentId(row.resident_id),
            before: before.zip(row.position_before),
            after: Standing::from_db(row.family_after, &row.state_after, &row.relationship_after)?,
        })
    })
    .collect::<anyhow::Result<_>>()?;
    let families = sqlx::query!(
        "SELECT family_id, rt_before FROM population_change_families WHERE change_id = $1",
        id.0
    )
    .fetch_all(conn)
    .await
    .context("reading what changed for families")?
    .into_iter()
    .map(|row| VoidedFamily {
        id: FamilyId(row.family_id),
        rt_before: row.rt_before,
    })
    .collect();
    Ok(Voided {
        id,
        seq: change.seq,
        kind: ChangeKind::from_db(&change.kind)?,
        people,
        families,
    })
}

/// Everyone in `families`, with the Family they are in.
fn members(families: &[StoredFamily]) -> impl Iterator<Item = (FamilyId, &StoredMember)> {
    families
        .iter()
        .flat_map(|family| family.members.iter().map(|member| (family.id, member)))
}

async fn read_all(
    conn: &mut PgConnection,
    ids: &[FamilyId],
) -> Result<Vec<StoredFamily>, ApiError> {
    let mut families = Vec::with_capacity(ids.len());
    for id in ids {
        families.extend(read(conn, *id).await?);
    }
    Ok(families)
}

/// Refuse while a later change stands that relies on this one, so that every
/// rule of [`super::order`] still holds between those that are left:
///
/// - one that did something to one of its people, unless their Family only took
///   them along;
/// - one that concerns a Family that it created, moved or used again;
/// - one that used a Family again that people would return to: another household
///   has it now;
/// - one that brought someone into a Family where only people lived whom the void
///   takes away. Without them it would have used the Family again, and it was not
///   dated as such.
///
/// # Errors
/// 409 `newer_change`, about the last of them.
async fn refuse_newer(
    conn: &mut PgConnection,
    change: &Voided,
    families: &[StoredFamily],
) -> Result<(), ApiError> {
    let people: Vec<Uuid> = change.people.iter().map(|person| person.id.0).collect();
    let changed: Vec<Uuid> = change.families.iter().map(|family| family.id.0).collect();
    let returned: Vec<Uuid> = change
        .people
        .iter()
        .filter_map(|person| person.returns_to().map(|family| family.0))
        .collect();
    let newer = sqlx::query!(
        "SELECT c.id, c.seq, c.happened_on
         FROM population_changes c
         WHERE c.voided_at IS NULL AND c.seq > $1 AND (
             EXISTS (
                 SELECT 1 FROM population_change_residents r
                 WHERE r.change_id = c.id
                   AND (r.family_before = ANY($3) OR r.family_after = ANY($3)
                        OR (r.resident_id = ANY($2)
                            AND (r.family_before, r.state_before, r.relationship_before)
                                IS DISTINCT FROM
                                (r.family_after, r.state_after, r.relationship_after)))
             ) OR EXISTS (
                 SELECT 1 FROM population_change_families f
                 WHERE f.change_id = c.id
                   AND f.family_id = ANY($4) AND NOT f.created AND c.kind <> $5
             ))
         ORDER BY c.seq DESC
         LIMIT 1",
        change.seq,
        &people,
        &changed,
        &returned,
        ChangeKind::Move.as_str(),
    )
    .fetch_optional(&mut *conn)
    .await
    .context("looking for newer changes")?
    .map(|row| (row.seq, ChangeId(row.id), row.happened_on));
    let relied_on = relied_on(conn, change, families).await?;
    match newer.into_iter().chain(relied_on).max_by_key(|one| one.0) {
        None => Ok(()),
        Some((_, id, happened_on)) => Err(ApiError::Conflict("newer_change").about(ProblemAbout {
            change_id: Some(id),
            date: Some(happened_on),
            ..ProblemAbout::default()
        })),
    }
}

/// The last later change that brought someone into a Family where, but for the
/// people of `change`, nobody lived.
async fn relied_on(
    conn: &mut PgConnection,
    change: &Voided,
    families: &[StoredFamily],
) -> anyhow::Result<Option<(i64, ChangeId, Date)>> {
    let entered: HashSet<FamilyId> = change
        .people
        .iter()
        .filter_map(VoidedPerson::entered)
        .collect();
    let mut last: Option<(i64, ChangeId, Date)> = None;
    for family in families.iter().filter(|one| entered.contains(&one.id)) {
        let mut living: HashSet<Uuid> = family
            .members
            .iter()
            .filter(|member| member.is_active())
            .filter(|member| change.people.iter().all(|person| person.id != member.id))
            .map(|member| member.id.0)
            .collect();
        let later = sqlx::query!(
            r#"SELECT c.id, c.seq, c.happened_on,
                      COALESCE(array_agg(r.resident_id)
                               FILTER (WHERE r.family_after = $2 AND r.state_after = $3), '{}')
                          AS "came!",
                      COALESCE(array_agg(r.resident_id)
                               FILTER (WHERE r.family_before = $2 AND r.state_before = $3), '{}')
                          AS "went!"
               FROM population_changes c
               JOIN population_change_residents r ON r.change_id = c.id
               WHERE c.voided_at IS NULL AND c.seq > $1 AND $2 IN (r.family_before, r.family_after)
                 AND (r.family_before, r.state_before)
                     IS DISTINCT FROM (r.family_after, r.state_after)
               GROUP BY c.id
               ORDER BY c.seq DESC"#,
            change.seq,
            family.id.0,
            ResidentState::Active.as_str(),
        )
        .fetch_all(&mut *conn)
        .await
        .context("reading who came and went since")?;
        // Back from who lives there now to who did before each of them.
        for row in later {
            living.retain(|resident| !row.came.contains(resident));
            living.extend(row.went);
            let is_last = last.is_none_or(|(seq, ..)| seq < row.seq);
            if !row.came.is_empty() && living.is_empty() && is_last {
                last = Some((row.seq, ChangeId(row.id), row.happened_on));
            }
        }
    }
    Ok(last)
}

/// With whoever returns, their Family still fits on the form.
fn check_fits(steps: &[Step], errors: &mut Vec<FieldError>) {
    let mut returning = steps.iter().filter(|step| {
        let before = step.before.map(|(before, _)| before.family);
        before != Some(step.after.family)
    });
    let is_full = |family: FamilyId| {
        let on_card = steps.iter().filter(|step| step.after.family == family);
        on_card.count() > MEMBERS_MAX
    };
    if returning.any(|step| is_full(step.after.family)) {
        errors.push(invalid("members", "too_many_items"));
    }
}

/// See that everyone lives in a Family with one head. When what is stored does
/// not give one, `given` has to say what each of its people is.
///
/// # Errors
/// 409 `relationships_needed`, about those people and their Families, also when
/// `given` is about others; 422 `validation_failed` (field `relationships`, codes
/// `invalid`, `head_missing`, `head_twice`).
fn settle_heads(steps: &mut [Step], given: &[NewRelationship]) -> Result<(), ApiError> {
    let mut living: BTreeMap<Uuid, Vec<(ResidentId, Relationship)>> = BTreeMap::new();
    for step in steps.iter() {
        if step.after.state == ResidentState::Active {
            let living = living.entry(step.after.family.0).or_default();
            living.push((step.resident, step.after.relationship));
        }
    }
    living.retain(|_, people| heads(people.iter().map(|(_, relationship)| *relationship)) != 1);
    if living.is_empty() {
        return if given.is_empty() {
            Ok(())
        } else {
            Err(wrong("invalid"))
        };
    }

    let asked: Vec<ResidentId> = living.values().flatten().map(|(id, _)| *id).collect();
    let answers: HashMap<ResidentId, Relationship> = given
        .iter()
        .map(|one| (one.resident, one.relationship))
        .collect();
    if given.len() != asked.len() || !asked.iter().all(|id| answers.contains_key(id)) {
        return Err(
            ApiError::Conflict("relationships_needed").about(ProblemAbout {
                resident_ids: asked,
                family_ids: living.into_keys().map(FamilyId).collect(),
                ..ProblemAbout::default()
            }),
        );
    }
    for people in living.values() {
        match heads(people.iter().map(|(id, _)| answers[id])) {
            0 => return Err(wrong("head_missing")),
            1 => {}
            _ => return Err(wrong("head_twice")),
        }
    }
    for step in steps {
        if let Some(relationship) = answers.get(&step.resident) {
            step.after.relationship = *relationship;
        }
    }
    Ok(())
}

/// Whoever returns has their old place on the card. When someone else has it by
/// now, that one and those after them make room, in the order they are in.
fn make_room(steps: &mut [Step]) {
    let returns = |step: &Step| {
        step.before
            .map(|(before, position)| (before.family, position))
            != Some((step.after.family, step.position))
    };
    let returned_to: BTreeSet<Uuid> = steps
        .iter()
        .filter(|step| returns(step))
        .map(|step| step.after.family.0)
        .collect();
    for family in returned_to {
        let mut card: Vec<&mut Step> = steps
            .iter_mut()
            .filter(|step| step.after.family.0 == family)
            .collect();
        card.sort_by_key(|step| (step.position, !returns(step), step.resident.0));
        let places = apart(card.iter().map(|step| step.position));
        for (step, place) in card.into_iter().zip(places) {
            step.position = place;
        }
    }
}

fn heads(relationships: impl Iterator<Item = Relationship>) -> usize {
    relationships
        .filter(|relationship| *relationship == Relationship::Head)
        .count()
}

fn wrong(code: &str) -> ApiError {
    let error: FieldError = invalid("relationships", code);
    ApiError::Validation(vec![error])
}

/// Put back the fields that a return wrote over, and take the NIK of whoever the
/// change recorded: it may be someone else's.
async fn put_data_back(conn: &mut PgConnection, id: ChangeId) -> Result<(), ApiError> {
    // Each key of `overwritten` is a column; what is not in it stays.
    sqlx::query!(
        "UPDATE residents r
         SET name = b.name, sex = b.sex, birth_date = b.birth_date, birth_place = b.birth_place,
             citizenship = b.citizenship, religion = b.religion, education = b.education,
             occupation = b.occupation, marital_status = b.marital_status, reads = b.reads,
             father_name = b.father_name, mother_name = b.mother_name, notes = b.notes,
             sex_corrected_on = b.sex_corrected_on,
             citizenship_corrected_on = b.citizenship_corrected_on
         FROM population_change_residents c
         JOIN residents now ON now.id = c.resident_id
         CROSS JOIN LATERAL jsonb_populate_record(now, c.overwritten) b
         WHERE c.change_id = $1 AND c.overwritten IS NOT NULL AND r.id = c.resident_id",
        id.0
    )
    .execute(&mut *conn)
    .await
    .context("putting back what a return wrote over")?;
    sqlx::query!(
        "UPDATE residents r SET entry_voided = true, nik = NULL, nik_mismatch = false
         FROM population_change_residents c
         WHERE c.change_id = $1 AND c.family_before IS NULL AND r.id = c.resident_id",
        id.0
    )
    .execute(conn)
    .await
    .context("voiding the entries")?;
    Ok(())
}

/// Whether each NIK says what is recorded now, with the birth date and sex from
/// before a return.
async fn compare_niks(conn: &mut PgConnection, families: &[StoredFamily]) -> Result<(), ApiError> {
    for member in families.iter().flat_map(|family| &family.members) {
        sqlx::query!(
            "UPDATE residents SET nik_mismatch = $2 WHERE id = $1 AND nik_mismatch <> $2",
            member.id.0,
            member.person.nik_mismatch(),
        )
        .execute(&mut *conn)
        .await
        .context("comparing a NIK")?;
    }
    Ok(())
}

/// Bring the Families back to their RT and address, unless the address was
/// corrected since. One that the change created is left without anyone and
/// without its card number, which may be another's.
async fn put_families_back(conn: &mut PgConnection, id: ChangeId) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE families f
         SET rt_id = COALESCE(c.rt_before, f.rt_id),
             address = CASE WHEN c.address_written
                                 AND f.address IS NOT DISTINCT FROM c.address_after
                            THEN c.address_before ELSE f.address END,
             card_number = CASE WHEN c.created THEN NULL ELSE f.card_number END
         FROM population_change_families c
         WHERE c.change_id = $1 AND f.id = c.family_id",
        id.0
    )
    .execute(conn)
    .await
    .context("putting the families back")?;
    Ok(())
}

/// As a change does: one entry for the void, which carries whoever it moved or
/// took along to another RT and never the reason, and one for each Family and
/// person whose own data is another now. The Families are as they were `before`
/// it and as they are `after` it.
async fn write_audit(
    conn: &mut PgConnection,
    actor: UserId,
    change: &Voided,
    steps: &[Step],
    (before, after): (&[StoredFamily], &[StoredFamily]),
) -> Result<(), ApiError> {
    let action = AuditAction::Update;
    let summary = match change.kind {
        ChangeKind::Birth => "Voided a birth",
        ChangeKind::Death => "Voided a death",
        ChangeKind::Arrival => "Voided an arrival",
        ChangeKind::Departure => "Voided a departure",
        ChangeKind::Move => "Voided an internal move",
        ChangeKind::Regroup => "Voided a split or join",
    };
    let mut moved: Vec<ResidentId> = steps
        .iter()
        .filter(|step| step.moves())
        .map(|step| step.resident)
        .collect();
    for (family, now) in before.iter().zip(after) {
        if family.card.rt_id != now.card.rt_id {
            let along = now.members.iter().filter(|member| member.is_active());
            moved.extend(along.map(|member| member.id));
        }
    }
    audit_change(conn, actor, action, change.id, summary, &moved).await?;
    for (family, now) in before.iter().zip(after) {
        if family.card.card_number != now.card.card_number {
            let cleared = vec![FieldChange::number("card_number")];
            let members: Vec<ResidentId> = family.members.iter().map(|member| member.id).collect();
            let summary = "Updated family";
            record_family(conn, actor, action, family.id, summary, cleared, &members).await?;
        }
    }
    let people: HashMap<ResidentId, &Person> = members(after)
        .map(|(_, member)| (member.id, &member.person))
        .collect();
    for (_, member) in members(before) {
        let changes = match people.get(&member.id) {
            Some(now) => member.person.changes(now),
            // Whoever was never here lost only their NIK.
            None if member.person.nik.is_some() => vec![FieldChange::number("nik")],
            None => Vec::new(),
        };
        if !changes.is_empty() {
            let summary = "Updated resident";
            record_resident(conn, actor, action, member.id, summary, changes).await?;
        }
    }
    Ok(())
}
