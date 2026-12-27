//! Every change of a Family and its members before the lock, and after it their
//! corrections (D-72, D-73).
//!
//! Writers lock in this order: the row of `population_state`, the RT, the
//! Families (by id), the numbers ([`lock_numbers`]), then what they write.
//! Whoever changes a member holds the member's Family. Each write also marks
//! the RTs it touched ([`touch_rt`]).

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::Deserialize;
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    FamilyDetail, FamilyFields, FamilyInput, Member, Person, ResidentDetail, ResidentState,
    StoredFamily, StoredMember,
    check::{
        MEMBERS_MAX, at, check_elsewhere, check_head, check_ids, check_known, check_numbers,
        check_rt, check_rt_of, checked, lock_numbers, taken, valid,
    },
    family_of, resident_in,
    store::{
        date_corrections, lock, lock_all, move_member, numbered, read, record_family,
        record_resident, save_member, touch,
    },
};
use crate::{
    ApiError, FieldError,
    audit::{AuditAction, FieldChange},
    error::ProblemAbout,
    ids::{ChangeId, FamilyId, ResidentId, UserId},
    population::{
        access::Mode, changes::Now, lists::Relationship, numbers::Number16, progress::touch_rt,
        recap::ChangeKind, state,
    },
    writes::invalid,
};

/// Where a Resident goes.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TransferInput {
    /// The Family they join.
    pub family_id: FamilyId,
    /// To the head of that Family.
    pub relationship: Relationship,
    /// `updated_at` of the Family they leave, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Which version of a Family is deleted.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteInput {
    /// `updated_at` of the Family, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// How [`create`] ended.
#[derive(Debug)]
pub enum Creation {
    New(FamilyDetail),
    /// The same save arrived before; the Family as it was saved then.
    Repeated(FamilyDetail),
}

/// The answer to a save whose id is already there: the Family when it holds
/// the same content, because the first answer was lost on the way.
async fn repeated(
    conn: &mut PgConnection,
    id: FamilyId,
    card: &FamilyFields,
    members: &[Member],
) -> Result<Option<Creation>, ApiError> {
    let Some(stored) = read(conn, id).await? else {
        return Ok(None);
    };
    if !stored.is_same(card, members) {
        return Err(ApiError::Conflict("stale_write"));
    }
    Ok(Some(Creation::Repeated(stored.into_detail(conn).await?)))
}

/// Record a Family with its members. `today` is the Village's date.
///
/// # Errors
/// 422 `validation_failed`; 409 `population_locked`, or `stale_write` when
/// another content was saved under the same id; 403
/// `resident_data_mode_mismatch`.
pub async fn create(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    today: Date,
    input: FamilyInput,
) -> Result<Creation, ApiError> {
    let id = input.id;
    let mut errors = Vec::new();
    let (card, members) = checked(input, today, &mut errors);
    // A malformed form was never saved, so it repeats nothing.
    let well_formed = errors.is_empty();

    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    check_rt(&mut tx, card.rt_id, &mut errors).await?;
    if well_formed && let Some(answer) = repeated(&mut tx, id, &card, &members).await? {
        return Ok(answer);
    }
    check_ids(&members, &mut errors);
    check_head(&members, &[], &mut errors);
    lock_numbers(&mut tx, &card, &members, &[]).await?;
    check_elsewhere(&mut tx, Some(id), &members, &mut errors).await?;
    check_numbers(&mut tx, id, &card, &members, &mut errors).await?;
    valid(errors)?;

    // Without a target this waits for any save that has the id or the card
    // number and is still running, and then tells which it was.
    let inserted = sqlx::query_scalar!(
        "INSERT INTO families (id, card_number, rt_id, address) VALUES ($1, $2, $3, $4)
         ON CONFLICT DO NOTHING RETURNING id",
        id.0,
        card.card_number.as_ref().map(Number16::as_str),
        card.rt_id.0,
        card.address,
    )
    .fetch_optional(&mut *tx)
    .await
    .context("saving the family")?;
    if inserted.is_none() {
        return match repeated(&mut tx, id, &card, &members).await? {
            Some(answer) => Ok(answer),
            None => Err(ApiError::Validation(vec![invalid(
                "card_number",
                "card_number_taken",
            )])),
        };
    }
    let mut residents = Vec::with_capacity(members.len());
    for (index, position, member) in numbered(&members) {
        residents.push(save_member(&mut tx, id, index, position, member).await?);
    }
    record_family(
        &mut tx,
        actor,
        AuditAction::Create,
        id,
        "Created family",
        Vec::new(),
        &residents,
    )
    .await?;
    touch_rt(&mut tx, &[card.rt_id.0]).await?;
    let saved = lock(&mut tx, id).await?.into_detail(&mut tx).await?;
    tx.commit().await.context("committing the family")?;
    Ok(Creation::New(saved))
}

/// Replace a Family with what the form holds. A member left out is deleted,
/// and one whose id nobody has is recorded under it, also when another User
/// removed that person meanwhile.
/// A form that changes nothing leaves no trace.
///
/// After the lock it only corrects: who is in the Family and at which RT it is
/// change on a date, through [`crate::population::changes`].
///
/// # Errors
/// 404 `family_not_found`; 409 `stale_write` when `updated_at` is not the
/// stored one; 422 `validation_failed`; 403 `resident_data_mode_mismatch`.
/// After the lock also 409 `members_fixed`, `use_a_move` or
/// `birth_date_of_event`, about that Birth.
pub async fn update(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    clock: Now,
    id: FamilyId,
    input: FamilyInput,
) -> Result<FamilyDetail, ApiError> {
    let updated_at = input.updated_at;
    let mut errors = Vec::new();
    let mut unknown = Vec::new();
    check_known(&input.members, &mut unknown);
    if input.id != id {
        errors.push(invalid("id", "invalid"));
    }
    if updated_at.is_none() {
        errors.push(invalid("updated_at", "required"));
    }
    let (card, members) = checked(input, clock.today, &mut errors);

    let mut tx = db.begin().await.context("starting transaction")?;
    let locked = state::begin_any(&mut tx, mode).await?.is_some();
    if !locked {
        check_rt(&mut tx, card.rt_id, &mut errors).await?;
    }
    let before = lock(&mut tx, id).await?;
    if updated_at.is_some_and(|updated_at| updated_at != before.updated_at) {
        return Err(ApiError::Conflict("stale_write"));
    }
    if locked {
        check_correction(&mut tx, &before, &card, &members).await?;
        check_redated(&mut tx, &before, &members, &mut errors).await?;
        errors.append(&mut unknown);
    }
    check_ids(&members, &mut errors);
    // After the lock everyone may have gone to other Families.
    if !(locked && before.members.is_empty()) {
        check_head(&members, &before.members, &mut errors);
    }
    lock_numbers(&mut tx, &card, &members, &before.members).await?;
    check_elsewhere(&mut tx, Some(id), &members, &mut errors).await?;
    check_numbers(&mut tx, id, &card, &members, &mut errors).await?;
    valid(errors)?;

    let card_changes = before.card.changes(&card);
    if !card_changes.is_empty() {
        sqlx::query!(
            "UPDATE families SET card_number = $2, rt_id = $3, address = $4 WHERE id = $1",
            id.0,
            card.card_number.as_ref().map(Number16::as_str),
            card.rt_id.0,
            card.address,
        )
        .execute(&mut *tx)
        .await
        .map_err(|error| taken(error, 0))?;
    }
    let written = save_members(&mut tx, actor, &before, &members).await?;
    if card_changes.is_empty() && !written.any {
        return before.into_detail(&mut tx).await;
    }
    if locked {
        date_members(&mut tx, &before, &members, clock).await?;
    }
    if !card_changes.is_empty() {
        record_family(
            &mut tx,
            actor,
            AuditAction::Update,
            id,
            "Updated family",
            card_changes,
            &written.residents,
        )
        .await?;
    } else if written.reordered {
        record_family(
            &mut tx,
            actor,
            AuditAction::Update,
            id,
            "Reordered the members of a family",
            Vec::new(),
            &written.residents,
        )
        .await?;
    }
    touch(&mut tx, &[id]).await?;
    touch_rt(&mut tx, &[before.card.rt_id.0, card.rt_id.0]).await?;
    let saved = lock(&mut tx, id).await?.into_detail(&mut tx).await?;
    tx.commit().await.context("committing the family")?;
    Ok(saved)
}

/// What a save may not do after the lock: only a dated change says who is in a
/// Family and where it is, and a recorded Birth is what dates the child.
///
/// # Errors
/// 409 `members_fixed`, `use_a_move` or `birth_date_of_event`, about that Birth.
async fn check_correction(
    conn: &mut PgConnection,
    before: &StoredFamily,
    card: &FamilyFields,
    members: &[Member],
) -> Result<(), ApiError> {
    let there: HashSet<ResidentId> = before.resident_ids().into_iter().collect();
    let sent: HashSet<ResidentId> = members.iter().filter_map(|member| member.id).collect();
    if sent != there || members.len() != there.len() {
        return Err(ApiError::Conflict("members_fixed"));
    }
    if card.rt_id != before.card.rt_id {
        return Err(ApiError::Conflict("use_a_move"));
    }
    let birth = sqlx::query!(
        "SELECT c.id, c.happened_on, r.resident_id
         FROM population_changes c
         JOIN population_change_residents r ON r.change_id = c.id
         WHERE r.resident_id = ANY($1) AND c.kind = $2 AND c.voided_at IS NULL
         ORDER BY c.seq LIMIT 1",
        &redated(before, members),
        ChangeKind::Birth.as_str(),
    )
    .fetch_optional(conn)
    .await
    .context("looking for the births")?;
    match birth {
        None => Ok(()),
        Some(birth) => Err(
            ApiError::Conflict("birth_date_of_event").about(ProblemAbout {
                change_id: Some(ChangeId(birth.id)),
                date: Some(birth.happened_on),
                resident_ids: vec![ResidentId(birth.resident_id)],
                ..ProblemAbout::default()
            }),
        ),
    }
}

/// Nobody came to the Village, changed Family, died or left before the day they
/// were born, so a corrected birth date is not after the first time they did.
async fn check_redated(
    conn: &mut PgConnection,
    before: &StoredFamily,
    members: &[Member],
    errors: &mut Vec<FieldError>,
) -> Result<(), ApiError> {
    let first: HashMap<Uuid, Date> = sqlx::query!(
        r#"SELECT r.resident_id, min(c.happened_on) AS "on!"
           FROM population_changes c
           JOIN population_change_residents r ON r.change_id = c.id
           WHERE r.resident_id = ANY($1) AND c.voided_at IS NULL
             AND (r.family_before, r.state_before) IS DISTINCT FROM (r.family_after, r.state_after)
           GROUP BY r.resident_id"#,
        &redated(before, members),
    )
    .fetch_all(conn)
    .await
    .context("looking for what happened first")?
    .into_iter()
    .map(|row| (row.resident_id, row.on))
    .collect();
    for (index, member) in members.iter().enumerate() {
        let first = member.id.and_then(|id| first.get(&id.0));
        if first.is_some_and(|first| member.person.birth_date > Some(*first)) {
            errors.push(invalid(&at(index, "birth_date"), "invalid"));
        }
    }
    Ok(())
}

/// The members whose birth date the form changes.
fn redated(before: &StoredFamily, members: &[Member]) -> Vec<Uuid> {
    with_stored(before, members)
        .filter(|(stored, member)| stored.person.birth_date != member.person.birth_date)
        .map(|(stored, _)| stored.id.0)
        .collect()
}

/// Each member of the form who was recorded before, with what was recorded.
fn with_stored<'a>(
    before: &'a StoredFamily,
    members: &'a [Member],
) -> impl Iterator<Item = (&'a StoredMember, &'a Member)> {
    members.iter().filter_map(|member| {
        let mut stored = before.members.iter();
        let stored = stored.find(|stored| Some(stored.id) == member.id)?;
        Some((stored, member))
    })
}

/// The recap counts a corrected sex or citizenship from today on, which ends the
/// undo of the lock (D-78, D-81).
async fn date_members(
    conn: &mut PgConnection,
    before: &StoredFamily,
    members: &[Member],
    clock: Now,
) -> Result<(), ApiError> {
    for (stored, member) in with_stored(before, members) {
        let (was, is) = (&stored.person, &member.person);
        if (was.sex, was.citizenship) != (is.sex, is.citizenship) {
            date_corrections(conn, stored.id, was, is, clock.today).await?;
            state::mark_changed(conn, clock.at).await?;
        }
    }
    Ok(())
}

/// What [`save_members`] did.
struct Written {
    /// Everyone in the Family now, in order.
    residents: Vec<ResidentId>,
    /// Someone joined, changed or went, or the order is another.
    any: bool,
    /// Members who stay stand in another order than before.
    reordered: bool,
}

/// Bring the stored members to `members`, with one Audit Entry for each
/// person who joins, changes or goes.
async fn save_members(
    conn: &mut PgConnection,
    actor: UserId,
    before: &StoredFamily,
    members: &[Member],
) -> Result<Written, ApiError> {
    let kept: HashMap<Uuid, &StoredMember> = before
        .members
        .iter()
        .filter(|stored| members.iter().any(|member| member.id == Some(stored.id)))
        .map(|stored| (stored.id.0, stored))
        .collect();
    let gone: Vec<Uuid> = before
        .members
        .iter()
        .map(|stored| stored.id.0)
        .filter(|id| !kept.contains_key(id))
        .collect();
    // First those who go, whose NIK or place as head may pass to another.
    sqlx::query!("DELETE FROM residents WHERE id = ANY($1)", &gone)
        .execute(&mut *conn)
        .await
        .context("deleting the members left out")?;
    for id in &gone {
        record_resident(
            conn,
            actor,
            AuditAction::Delete,
            ResidentId(*id),
            "Deleted resident",
            Vec::new(),
        )
        .await?;
    }

    let stored_of = |member: &Member| member.id.and_then(|id| kept.get(&id.0).copied());
    let edited: Vec<Uuid> = members
        .iter()
        .filter_map(|member| stored_of(member).filter(|stored| stored.person != member.person))
        .map(|stored| stored.id.0)
        .collect();
    // The indexes on the head and on the NIK are checked row by row, so when
    // two members trade either, both let go of it before anyone takes it.
    sqlx::query!(
        "UPDATE residents
         SET nik = NULL,
             relationship = CASE relationship WHEN 'head' THEN 'other' ELSE relationship END
         WHERE id = ANY($1)",
        &edited
    )
    .execute(&mut *conn)
    .await
    .context("freeing the numbers and the head")?;

    let mut any = !gone.is_empty();
    let mut residents = Vec::with_capacity(members.len());
    for (index, position, member) in numbered(members) {
        let stored = stored_of(member);
        if let Some(stored) = stored
            && stored.person == member.person
        {
            // To close a gap, or because of a new order, which is told below.
            if stored.position != position {
                move_member(conn, stored.id, position).await?;
            }
            residents.push(stored.id);
            continue;
        }
        any = true;
        let id = save_member(conn, before.id, index, position, member).await?;
        residents.push(id);
        let (action, summary, changes) = match stored {
            None => (AuditAction::Create, "Created resident", Vec::new()),
            Some(stored) => (
                AuditAction::Update,
                "Updated resident",
                stored.person.changes(&member.person),
            ),
        };
        record_resident(conn, actor, action, id, summary, changes).await?;
    }
    let order = |ids: Vec<ResidentId>| -> Vec<ResidentId> {
        ids.into_iter()
            .filter(|id| kept.contains_key(&id.0))
            .collect()
    };
    let reordered = order(before.resident_ids()) != order(residents.clone());
    Ok(Written {
        residents,
        any: any || reordered,
        reordered,
    })
}

/// Delete a Family with everyone recorded in it. Only before the Baseline is
/// locked, which [`state::begin_write`] sees to (D-72).
///
/// # Errors
/// 404 `family_not_found`; 409 `population_locked`; 403
/// `resident_data_mode_mismatch`.
pub async fn delete(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    id: FamilyId,
    input: &DeleteInput,
) -> Result<(), ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    let family = lock(&mut tx, id).await?;
    if family.updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    sqlx::query!("DELETE FROM residents WHERE family_id = $1", id.0)
        .execute(&mut *tx)
        .await
        .context("deleting the members")?;
    delete_family(&mut tx, actor, id, &family.resident_ids()).await?;
    touch_rt(&mut tx, &[family.card.rt_id.0]).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(())
}

/// Delete a Family that nobody is recorded in any more; `residents` are those
/// it held.
async fn delete_family(
    conn: &mut PgConnection,
    actor: UserId,
    id: FamilyId,
    residents: &[ResidentId],
) -> Result<(), ApiError> {
    sqlx::query!("DELETE FROM families WHERE id = $1", id.0)
        .execute(&mut *conn)
        .await
        .context("deleting the family")?;
    record_family(
        conn,
        actor,
        AuditAction::Delete,
        id,
        "Deleted family",
        Vec::new(),
        residents,
    )
    .await
}

/// Move one Resident to another Family, as its last member. The Family they
/// leave is deleted when nobody is recorded in it any more.
///
/// # Errors
/// 404 `resident_not_found`; 409 `head_must_stay` for the head of others who
/// stay, `stale_write` when `updated_at` is not that of the Family they leave,
/// or `population_locked`; 422 `validation_failed` (field `family_id`, codes
/// `family_not_found`, `invalid`, `too_many_items`; field `rt_id`, code
/// `rt_inactive`; field `relationship`, codes `head_twice`, `head_missing`);
/// 403 `resident_data_mode_mismatch`.
pub async fn transfer(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    id: ResidentId,
    input: TransferInput,
) -> Result<ResidentDetail, ApiError> {
    let one = |field: &str, code: &str| ApiError::Validation(vec![invalid(field, code)]);
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    let from = family_of(&mut tx, id).await?;
    let to = input.family_id;
    if from == to {
        return Err(one("family_id", "invalid"));
    }
    let mut errors = Vec::new();
    let rt = check_rt_of(&mut tx, to, &mut errors).await?;
    // Both at once, so two transfers cannot wait for each other.
    lock_all(&mut tx, &[from, to]).await?;
    // Read again under the lock: the Resident or the Family may be gone.
    let left = read(&mut tx, from).await?;
    let Some(left) = left.filter(|family| family.updated_at == input.updated_at) else {
        return Err(ApiError::Conflict("stale_write"));
    };
    let Some(mover) = left.members.iter().find(|member| member.id == id) else {
        return Err(ApiError::Conflict("stale_write"));
    };
    let Some(joined) = read(&mut tx, to).await? else {
        return Err(one("family_id", "family_not_found"));
    };
    // It moved after its RT was looked at.
    if rt != Some(joined.card.rt_id) {
        return Err(ApiError::Conflict("stale_write"));
    }
    valid(errors)?;
    let others_stay = left
        .members
        .iter()
        .any(|member| member.id != id && member.state == ResidentState::Active);
    if mover.is_active_head() && others_stay {
        return Err(ApiError::Conflict("head_must_stay"));
    }
    if joined.members.len() >= MEMBERS_MAX {
        return Err(one("family_id", "too_many_items"));
    }
    if mover.state == ResidentState::Active {
        let has_head = joined.members.iter().any(StoredMember::is_active_head);
        match (has_head, input.relationship == Relationship::Head) {
            (true, true) => return Err(one("relationship", "head_twice")),
            (false, false) => return Err(one("relationship", "head_missing")),
            _ => {}
        }
    }

    sqlx::query!(
        "UPDATE residents
         SET family_id = $2, relationship = $3,
             position = (SELECT COALESCE(MAX(position), 0) + 1
                         FROM residents WHERE family_id = $2)
         WHERE id = $1",
        id.0,
        to.0,
        input.relationship.as_str(),
    )
    .execute(&mut *tx)
    .await
    .context("moving the resident")?;
    let arrived = Person {
        relationship: input.relationship,
        ..mover.person.clone()
    };
    let mut changes = vec![FieldChange::personal(
        "family_id",
        from.0.to_string().into(),
        to.0.to_string().into(),
    )];
    changes.extend(mover.person.changes(&arrived));
    record_resident(
        &mut tx,
        actor,
        AuditAction::Update,
        id,
        "Moved a resident to another family",
        changes,
    )
    .await?;
    if left.members.len() == 1 {
        delete_family(&mut tx, actor, from, &[id]).await?;
    }
    touch(&mut tx, &[from, to]).await?;
    touch_rt(&mut tx, &[left.card.rt_id.0, joined.card.rt_id.0]).await?;
    let saved = lock(&mut tx, to).await?.into_detail(&mut tx).await?;
    tx.commit().await.context("committing the transfer")?;
    resident_in(saved, id)
}
