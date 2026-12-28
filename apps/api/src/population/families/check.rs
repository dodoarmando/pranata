//! What a form must fulfil before its Family is saved (D-72). The checks add
//! what is wrong to a list, so that the form can show every mistake at once.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use sqlx::PgConnection;
use time::{Date, format_description::well_known::Iso8601};
use uuid::Uuid;

use super::{
    FamilyFields, FamilyInput, Member, MemberInput, Person, ResidentState, StoredMember, full,
};
use crate::{
    ApiError, FieldError,
    content::optional_text,
    ids::{FamilyId, RegionUnitId, ResidentId},
    population::{
        lists::{Occupation, Relationship},
        numbers::Number16,
    },
    writes::invalid,
};

pub(in crate::population) const MEMBERS_MAX: usize = 40;
pub(in crate::population) const ADDRESS_MAX: usize = 200;
/// Names of people and places.
pub(in crate::population) const NAME_MAX: usize = 100;
pub(in crate::population) const NOTES_MAX: usize = 500;
/// Nobody a Village can record was born earlier; a typing mistake was.
const FIRST_BIRTH_YEAR: i32 = 1900;

/// As many digits as a NIK or a family card number has.
const NUMBER_DIGITS: usize = 16;

/// Whether a text holds a whole number, however it was spaced out.
fn holds_number(text: &str) -> bool {
    let mut digits = 0;
    for character in text.chars() {
        if character.is_numeric() {
            digits += 1;
            if digits == NUMBER_DIGITS {
                return true;
            }
        } else if !(character.is_whitespace() || matches!(character, '.' | '-')) {
            digits = 0;
        }
    }
    false
}

/// A text the User is free to write. It may hold no NIK or family card number,
/// which would be shown and printed unmasked (D-68, D-77).
pub(in crate::population) fn free_text(
    field: &str,
    value: Option<String>,
    max: usize,
    errors: &mut Vec<FieldError>,
) -> Option<String> {
    let text = optional_text(field, value, max, errors);
    if text.as_deref().is_some_and(holds_number) {
        errors.push(invalid(field, "number_in_text"));
    }
    text
}

/// How a field error names a field of one member.
pub(super) fn at(index: usize, field: &str) -> String {
    format!("members.{index}.{field}")
}

/// A number as typed; a blank one is not known yet, and `wrong` is the error
/// of one that is not 16 digits.
pub(in crate::population) fn typed_number(
    text: Option<&str>,
    wrong: FieldError,
    errors: &mut Vec<FieldError>,
) -> Option<Number16> {
    let number = Number16::parse(present(text)?);
    if number.is_none() {
        errors.push(wrong);
    }
    number
}

/// What is left of a text once trimmed, if anything.
pub(in crate::population) fn present(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// A birth date as typed. An impossible one, such as 31 February, is refused.
pub(in crate::population) fn typed_birth_date(
    field: &str,
    text: Option<&str>,
    today: Date,
    errors: &mut Vec<FieldError>,
) -> Option<Date> {
    match Date::parse(present(text)?, &Iso8601::DATE) {
        Ok(date) if date > today => {
            errors.push(invalid(field, "birth_date_future"));
            None
        }
        Ok(date) if date.year() >= FIRST_BIRTH_YEAR => Some(date),
        _ => {
            errors.push(invalid(field, "invalid"));
            None
        }
    }
}

/// Check one member; what is wrong goes to `errors`.
pub(in crate::population) fn checked_member(
    index: usize,
    input: MemberInput,
    today: Date,
    errors: &mut Vec<FieldError>,
) -> Member {
    let name = free_text(&at(index, "name"), Some(input.name), NAME_MAX, errors);
    if name.is_none() {
        errors.push(invalid(&at(index, "name"), "required"));
    }
    if input
        .occupation
        .is_some_and(|code| Occupation::new(code).is_none())
    {
        errors.push(invalid(&at(index, "occupation"), "invalid"));
    }
    let person = Person {
        nik: typed_number(
            input.nik.as_deref(),
            invalid(&at(index, "nik"), "nik_format"),
            errors,
        ),
        name: name.unwrap_or_default(),
        sex: input.sex,
        relationship: input.relationship,
        birth_date: typed_birth_date(
            &at(index, "birth_date"),
            input.birth_date.as_deref(),
            today,
            errors,
        ),
        birth_place: free_text(
            &at(index, "birth_place"),
            input.birth_place,
            NAME_MAX,
            errors,
        ),
        citizenship: input.citizenship,
        religion: input.religion,
        education: input.education,
        occupation: input.occupation,
        marital_status: input.marital_status,
        reads: input.reads,
        father_name: free_text(
            &at(index, "father_name"),
            input.father_name,
            NAME_MAX,
            errors,
        ),
        mother_name: free_text(
            &at(index, "mother_name"),
            input.mother_name,
            NAME_MAX,
            errors,
        ),
        notes: free_text(&at(index, "notes"), input.notes, NOTES_MAX, errors),
    };
    Member {
        id: input.id,
        person,
    }
}

/// Check the Family's own fields.
pub(in crate::population) fn checked_card(
    rt_id: RegionUnitId,
    card_number: Option<&str>,
    address: Option<String>,
    errors: &mut Vec<FieldError>,
) -> FamilyFields {
    FamilyFields {
        rt_id,
        card_number: typed_number(
            card_number,
            invalid("card_number", "card_number_format"),
            errors,
        ),
        address: free_text("address", address, ADDRESS_MAX, errors),
    }
}

/// Check what needs no other row. What is wrong goes to `errors`, so that the
/// form can show every mistake at once.
pub(in crate::population) fn checked(
    input: FamilyInput,
    today: Date,
    errors: &mut Vec<FieldError>,
) -> (FamilyFields, Vec<Member>) {
    let card = checked_card(
        input.rt_id,
        input.card_number.as_deref(),
        input.address,
        errors,
    );
    if input.members.len() > MEMBERS_MAX {
        errors.push(invalid("members", "too_many_items"));
    }
    let members: Vec<Member> = input
        .members
        .into_iter()
        .enumerate()
        .map(|(index, member)| checked_member(index, member, today, errors))
        .collect();

    check_niks(card.card_number.as_ref(), &members, errors);
    (card, members)
}

/// No NIK stands twice in the form or is the number of the card itself.
pub(in crate::population) fn check_niks(
    card_number: Option<&Number16>,
    members: &[Member],
    errors: &mut Vec<FieldError>,
) {
    let mut seen = HashSet::new();
    for (index, member) in members.iter().enumerate() {
        let Some(nik) = &member.person.nik else {
            continue;
        };
        if card_number == Some(nik) {
            errors.push(invalid(&at(index, "nik"), "nik_is_card_number"));
        } else if !seen.insert(nik.as_str()) {
            errors.push(invalid(&at(index, "nik"), "nik_twice"));
        }
    }
}

/// What nobody may lack who enters after the lock, because every recap counts
/// it (D-63): the birth date and the citizenship. One that cannot be read is
/// refused already.
pub(in crate::population) fn check_known(members: &[MemberInput], errors: &mut Vec<FieldError>) {
    for (index, member) in members.iter().enumerate() {
        if present(member.birth_date.as_deref()).is_none() {
            errors.push(invalid(&at(index, "birth_date"), "required"));
        }
        if member.citizenship.is_none() {
            errors.push(invalid(&at(index, "citizenship"), "required"));
        }
    }
}

/// Nobody enters the Village before they were born.
pub(in crate::population) fn check_born(
    members: &[Member],
    entered_on: Date,
    errors: &mut Vec<FieldError>,
) {
    for (index, member) in members.iter().enumerate() {
        if member.person.birth_date > Some(entered_on) {
            errors.push(invalid(&at(index, "birth_date"), "invalid"));
        }
    }
}

/// Nor does anything happen to them before that. The forms do not show the birth
/// dates of people who are recorded, so the error is at the date of the change.
pub(in crate::population) fn check_born_by(
    people: &[&StoredMember],
    happened_on: Date,
    errors: &mut Vec<FieldError>,
) {
    if people
        .iter()
        .any(|member| member.person.birth_date > Some(happened_on))
    {
        errors.push(invalid("header.happened_on", "invalid"));
    }
}

/// Nobody came to the Village, changed Family, died or left before the day they
/// were born, so the birth date that the form gives any of `residents` is not
/// after the first time they did.
pub(in crate::population) async fn check_born_first(
    conn: &mut PgConnection,
    residents: &[Uuid],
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
        residents,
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

/// People enter a Family: with them it fits on the form and has one head.
pub(in crate::population) fn check_entry(
    stored: &[StoredMember],
    entering: &[Member],
    errors: &mut Vec<FieldError>,
) {
    if entering.is_empty() {
        errors.push(invalid("members", "required"));
        return;
    }
    check_ids(entering, errors);
    let returning = stored
        .iter()
        .filter(|member| entering.iter().any(|one| one.id == Some(member.id)))
        .count();
    if stored.len() - returning + entering.len() > MEMBERS_MAX {
        errors.push(invalid("members", "too_many_items"));
    }
    let heads = stored.iter().filter(|m| m.is_active_head()).count()
        + entering
            .iter()
            .filter(|member| member.person.relationship == Relationship::Head)
            .count();
    match heads {
        0 => errors.push(invalid("members", "head_missing")),
        1 => {}
        _ => errors.push(invalid("members", "head_twice")),
    }
}

/// Exactly one of the active members is the head (D-72). `stored` tells who
/// is no longer active; a new member is.
pub(in crate::population) fn check_head(
    members: &[Member],
    stored: &[StoredMember],
    errors: &mut Vec<FieldError>,
) {
    let inactive: HashSet<Uuid> = stored
        .iter()
        .filter(|member| member.state != ResidentState::Active)
        .map(|member| member.id.0)
        .collect();
    let active: Vec<&Member> = members
        .iter()
        .filter(|member| member.id.is_none_or(|id| !inactive.contains(&id.0)))
        .collect();
    let heads = active
        .iter()
        .filter(|member| member.person.relationship == Relationship::Head)
        .count();
    if heads > 1 {
        errors.push(invalid("members", "head_twice"));
    } else if heads == 0 && (members.is_empty() || !active.is_empty()) {
        errors.push(invalid("members", "head_missing"));
    }
}

/// Nobody stands twice in the form.
pub(super) fn check_ids(members: &[Member], errors: &mut Vec<FieldError>) {
    let mut seen = HashSet::new();
    for (index, member) in members.iter().enumerate() {
        if member.id.is_some_and(|id| !seen.insert(id.0)) {
            errors.push(invalid(&at(index, "id"), "invalid"));
        }
    }
}

/// The refusal of a member whose id is a person of another Family.
pub(super) fn elsewhere(index: usize) -> FieldError {
    invalid(&at(index, "id"), "resident_elsewhere")
}

/// Nobody in the form is recorded in another Family: only a transfer moves a
/// person. An id that nobody has is a new person's. Without a `family` they are
/// all new, so none may be recorded anywhere.
pub(in crate::population) async fn check_elsewhere(
    conn: &mut PgConnection,
    family: Option<FamilyId>,
    members: &[Member],
    errors: &mut Vec<FieldError>,
) -> Result<(), ApiError> {
    let ids: Vec<Uuid> = members
        .iter()
        .filter_map(|member| member.id.map(|id| id.0))
        .collect();
    let others: HashSet<Uuid> = sqlx::query_scalar!(
        "SELECT id FROM residents WHERE id = ANY($1) AND family_id IS DISTINCT FROM $2",
        &ids,
        family.map(|family| family.0),
    )
    .fetch_all(conn)
    .await
    .context("looking for the members in other families")?
    .into_iter()
    .collect();
    for (index, member) in members.iter().enumerate() {
        if member.id.is_some_and(|id| others.contains(&id.0)) {
            errors.push(elsewhere(index));
        }
    }
    Ok(())
}

/// The RT must exist and be active. Held `FOR SHARE`, which holds off its
/// deactivation until this Family is there to be seen.
pub(in crate::population) async fn check_rt(
    conn: &mut PgConnection,
    rt: RegionUnitId,
    errors: &mut Vec<FieldError>,
) -> Result<(), ApiError> {
    let active = sqlx::query_scalar!(
        "SELECT is_active FROM region_units WHERE id = $1 AND level = 'rt' FOR SHARE",
        rt.0
    )
    .fetch_optional(conn)
    .await
    .context("locking the RT")?;
    match active {
        Some(true) => {}
        Some(false) => errors.push(invalid("rt_id", "rt_inactive")),
        None => errors.push(invalid("rt_id", "rt_unknown")),
    }
    Ok(())
}

/// As [`check_rt`], for the RT of a Family that someone joins. The answer is
/// that RT, or `None` when there is no such Family. Call it before the Family
/// is locked, and see under that lock that the Family is still there.
pub(in crate::population) async fn check_rt_of(
    conn: &mut PgConnection,
    family: FamilyId,
    errors: &mut Vec<FieldError>,
) -> Result<Option<RegionUnitId>, ApiError> {
    let rt = sqlx::query_scalar!("SELECT rt_id FROM families WHERE id = $1", family.0)
        .fetch_optional(&mut *conn)
        .await
        .context("reading the RT of the family")?
        .map(RegionUnitId);
    if let Some(rt) = rt {
        check_rt(conn, rt, errors).await?;
    }
    Ok(rt)
}

/// Key of the advisory lock that serialises the saves that hold a number:
/// "NIKS" in the high half, as the other keys are told apart.
const NUMBERS_LOCK_KEY: i64 = 0x4e49_4b53_0000_0000;

/// Let one save at a time write numbers and people under an id of the form's
/// making, when this one holds any. Two that insert the same new NIKs or ids
/// in opposite order would otherwise each wait for the other's row. `stored`
/// are the members the Family has already, who are not inserted. Take it before
/// [`check_numbers`] and [`check_elsewhere`].
///
/// It cannot close a circle with the row locks. Whoever waits here holds only
/// rows it has locked but not yet written: the Baseline's and an RT's, shared,
/// and its own Family's. Whoever got it takes no lock on another Family's row
/// after it, and waits at a unique index only for a write that needs no more
/// of anyone: every number and new id another save has written is committed by
/// then, so the checks see it, and one that is being given up still counts as
/// taken.
pub(in crate::population) async fn lock_numbers(
    conn: &mut PgConnection,
    card: &FamilyFields,
    members: &[Member],
    stored: &[StoredMember],
) -> Result<(), ApiError> {
    let is_new = |id: ResidentId| stored.iter().all(|member| member.id != id);
    let holds_any = card.card_number.is_some()
        || members
            .iter()
            .any(|member| member.person.nik.is_some() || member.id.is_some_and(is_new));
    if !holds_any {
        return Ok(());
    }
    sqlx::query_scalar!(
        r#"SELECT pg_advisory_xact_lock($1) IS NOT NULL AS "locked!""#,
        NUMBERS_LOCK_KEY
    )
    .fetch_one(conn)
    .await
    .context("locking the numbers")?;
    Ok(())
}

/// The Family that has a card number, whether anyone still lives in it or not.
pub(in crate::population) async fn card_holder(
    conn: &mut PgConnection,
    number: &Number16,
) -> Result<Option<FamilyId>, ApiError> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM families WHERE card_number = $1",
        number.as_str()
    )
    .fetch_optional(conn)
    .await
    .context("looking for the card number")?
    .map(FamilyId))
}

/// Someone recorded who has a NIK of the form.
#[derive(Debug, Clone, Copy)]
pub(in crate::population) struct NikHolder {
    /// The place in the form of the member with that NIK.
    pub(in crate::population) index: usize,
    pub(in crate::population) resident: ResidentId,
    pub(in crate::population) family: FamilyId,
    pub(in crate::population) state: ResidentState,
}

impl NikHolder {
    /// The refusal of the NIK they have.
    pub(in crate::population) fn refused(&self) -> FieldError {
        invalid(&at(self.index, "nik"), "nik_taken")
    }
}

/// Everyone recorded who has a NIK of the form, in its order, whether they
/// still live here or not.
pub(in crate::population) async fn nik_holders(
    conn: &mut PgConnection,
    members: &[Member],
) -> Result<Vec<NikHolder>, ApiError> {
    let niks: Vec<String> = members
        .iter()
        .filter_map(|member| member.person.nik.as_ref().map(full))
        .collect();
    let found = sqlx::query!(
        r#"SELECT id, family_id, state, nik AS "nik!" FROM residents WHERE nik = ANY($1)"#,
        &niks,
    )
    .fetch_all(conn)
    .await
    .context("looking for the NIKs")?;
    let mut holders = Vec::with_capacity(found.len());
    for (index, member) in members.iter().enumerate() {
        let nik = member.person.nik.as_ref().map(Number16::as_str);
        if let Some(row) = found.iter().find(|row| Some(row.nik.as_str()) == nik) {
            holders.push(NikHolder {
                index,
                resident: ResidentId(row.id),
                family: FamilyId(row.family_id),
                state: ResidentState::from_db(&row.state)?,
            });
        }
    }
    Ok(holders)
}

/// No other Family has one of these numbers, whether its people still live
/// here or not (D-72).
pub(in crate::population) async fn check_numbers(
    conn: &mut PgConnection,
    family: FamilyId,
    card: &FamilyFields,
    members: &[Member],
    errors: &mut Vec<FieldError>,
) -> Result<(), ApiError> {
    if let Some(number) = &card.card_number {
        let holder = card_holder(conn, number).await?;
        if holder.is_some_and(|holder| holder != family) {
            errors.push(invalid("card_number", "card_number_taken"));
        }
    }
    let holders = nik_holders(conn, members).await?;
    errors.extend(
        holders
            .iter()
            .filter(|holder| holder.family != family)
            .map(NikHolder::refused),
    );
    Ok(())
}

/// Map a unique violation to the field error the checks would have given: a
/// save that ran at the same time got there first. `position` is the place in
/// the form of the member being written.
pub(in crate::population) fn taken(error: sqlx::Error, position: usize) -> ApiError {
    let found = match error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::constraint)
    {
        Some("families_card_number_key") => invalid("card_number", "card_number_taken"),
        Some("residents_nik_key") => invalid(&at(position, "nik"), "nik_taken"),
        Some("residents_one_head_idx") => invalid("members", "head_twice"),
        _ => return error.into(),
    };
    ApiError::Validation(vec![found])
}

pub(in crate::population) fn valid(errors: Vec<FieldError>) -> Result<(), ApiError> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Validation(errors))
    }
}
