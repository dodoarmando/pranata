//! Families and their Residents (D-72, D-73). A Family is read and written
//! with its members as one thing: one write path, one `updated_at`, one form.
//!
//! Writers lock in this order: the row of [`state::begin_write`], the RT, the
//! Families (by id), then their Residents. Whoever changes a member holds the
//! member's Family.

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    FamilyRef, Place,
    access::Mode,
    lists::{
        Citizenship, Education, MaritalStatus, Occupation, Reads, Relationship, Religion, Sex,
    },
    numbers::{self, Number16},
    places, state,
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    content::{iso_date_opt, optional_text},
    ids::{FamilyId, RegionUnitId, ResidentId, UserId},
    writes::invalid,
};

const MEMBERS_MAX: usize = 40;
const ADDRESS_MAX: usize = 200;
/// Names of people and places.
const NAME_MAX: usize = 100;
const NOTES_MAX: usize = 500;
/// Nobody a Village can record was born earlier; a typing mistake was.
const FIRST_BIRTH_YEAR: i32 = 1900;

/// A Family as the form sends it, and as a reveal answers it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FamilyInput {
    /// The client makes it up once per form, so that a repeated save makes one
    /// Family: the same id with the same content answers with what is there,
    /// with other content 409 `stale_write`.
    pub id: FamilyId,
    /// Opaque value; send back exactly as received. `null` for a new Family.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub updated_at: Option<OffsetDateTime>,
    #[schema(value_type = Uuid)]
    pub rt_id: RegionUnitId,
    /// 16 digits, or `null` while it is not known.
    pub card_number: Option<String>,
    /// Street or house, at most 200 characters.
    pub address: Option<String>,
    /// 1 to 40, in the order of the family card.
    pub members: Vec<MemberInput>,
}

/// One member of a [`FamilyInput`]. Text is trimmed and an empty one is
/// `null`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MemberInput {
    /// `null` for a member who is not recorded yet.
    pub id: Option<ResidentId>,
    /// 16 digits, or `null` while it is not known.
    pub nik: Option<String>,
    /// 1 to 100 characters.
    pub name: String,
    pub sex: Sex,
    pub relationship: Relationship,
    /// `YYYY-MM-DD`, not after today in the Village's time zone.
    #[schema(format = Date)]
    pub birth_date: Option<String>,
    /// At most 100 characters.
    pub birth_place: Option<String>,
    pub citizenship: Option<Citizenship>,
    pub religion: Option<Religion>,
    pub education: Option<Education>,
    /// The number of an occupation in the list.
    pub occupation: Option<i16>,
    pub marital_status: Option<MaritalStatus>,
    pub reads: Option<Reads>,
    /// At most 100 characters.
    pub father_name: Option<String>,
    /// At most 100 characters.
    pub mother_name: Option<String>,
    /// At most 500 characters.
    pub notes: Option<String>,
}

/// Whether a Resident counts as living in the Village.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResidentState {
    Active,
    Died,
    Left,
}

impl ResidentState {
    fn from_db(value: &str) -> anyhow::Result<Self> {
        match value {
            "active" => Ok(Self::Active),
            "died" => Ok(Self::Died),
            "left" => Ok(Self::Left),
            other => anyhow::bail!("unknown stored resident state {other}"),
        }
    }
}

/// A Family with its numbers masked (D-68).
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct FamilyDetail {
    pub id: FamilyId,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    pub place: Place,
    pub address: Option<String>,
    pub card_number_masked: Option<String>,
    /// In the order of the family card.
    pub members: Vec<MemberDetail>,
}

/// A Resident with the NIK masked (D-68).
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct MemberDetail {
    pub id: ResidentId,
    pub nik_masked: Option<String>,
    /// The NIK says another birth date or sex.
    pub nik_mismatch: bool,
    pub state: ResidentState,
    pub name: String,
    pub sex: Sex,
    pub relationship: Relationship,
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub birth_date: Option<Date>,
    pub birth_place: Option<String>,
    pub citizenship: Option<Citizenship>,
    pub religion: Option<Religion>,
    pub education: Option<Education>,
    pub occupation: Option<i16>,
    pub marital_status: Option<MaritalStatus>,
    pub reads: Option<Reads>,
    pub father_name: Option<String>,
    pub mother_name: Option<String>,
    pub notes: Option<String>,
}

/// One Resident and the Family they belong to.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ResidentDetail {
    pub resident: MemberDetail,
    pub family: FamilyDetail,
}

/// The full numbers of one Resident.
#[derive(Debug, Serialize, ToSchema)]
pub struct ResidentNumbers {
    pub nik: Option<String>,
    /// Of the Family they belong to.
    pub card_number: Option<String>,
}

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

/// What a form wants to know about before it is saved. A number is looked up
/// only when it is complete, a name only together with a birth date.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LookupInput {
    pub card_number: Option<String>,
    pub nik: Option<String>,
    pub name: Option<String>,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub birth_date: Option<String>,
    /// The Family being edited, which is not a match of itself.
    pub except_family: Option<FamilyId>,
}

/// By what a Family was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    CardNumber,
    Nik,
    NameAndBirthDate,
}

/// A Family that already has what was looked up. It names the Family, never a
/// number.
#[derive(Debug, Serialize, ToSchema)]
pub struct LookupMatch {
    pub kind: MatchKind,
    pub family: FamilyRef,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LookupResult {
    pub matches: Vec<LookupMatch>,
}

/// How [`create`] ended.
#[derive(Debug)]
pub enum Creation {
    New(FamilyDetail),
    /// The same save arrived before; the Family as it was saved then.
    Repeated(FamilyDetail),
}

/// The Family's own fields.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FamilyFields {
    rt_id: RegionUnitId,
    card_number: Option<Number16>,
    address: Option<String>,
}

/// The fields of one person. What the Audit Log records of a change is this,
/// serialized, without the NIK.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Person {
    #[serde(skip)]
    nik: Option<Number16>,
    name: String,
    sex: Sex,
    relationship: Relationship,
    #[serde(serialize_with = "iso_date_opt")]
    birth_date: Option<Date>,
    birth_place: Option<String>,
    citizenship: Option<Citizenship>,
    religion: Option<Religion>,
    education: Option<Education>,
    occupation: Option<i16>,
    marital_status: Option<MaritalStatus>,
    reads: Option<Reads>,
    father_name: Option<String>,
    mother_name: Option<String>,
    notes: Option<String>,
}

/// A member as submitted, checked.
struct Member {
    id: Option<ResidentId>,
    person: Person,
}

/// A member as stored.
struct StoredMember {
    id: ResidentId,
    position: i16,
    state: ResidentState,
    nik_mismatch: bool,
    person: Person,
}

/// A Family as stored.
struct StoredFamily {
    id: FamilyId,
    updated_at: OffsetDateTime,
    card: FamilyFields,
    members: Vec<StoredMember>,
}

impl Person {
    fn nik_mismatch(&self) -> bool {
        self.nik.as_ref().is_some_and(|nik| {
            let differs = numbers::mismatch(nik, self.birth_date, self.sex);
            differs.birth_date || differs.sex
        })
    }

    /// What changed, for the Audit Log.
    fn changes(&self, after: &Self) -> Vec<FieldChange> {
        let nik = (self.nik != after.nik).then(|| FieldChange::number("nik"));
        let rest = audit::diff(self, after)
            .into_iter()
            .map(|change| FieldChange::personal(&change.field, change.before, change.after));
        nik.into_iter().chain(rest).collect()
    }
}

impl FamilyFields {
    /// What changed, for the Audit Log.
    fn changes(&self, after: &Self) -> Vec<FieldChange> {
        let mut changes = Vec::new();
        if self.card_number != after.card_number {
            changes.push(FieldChange::number("card_number"));
        }
        if self.address != after.address {
            changes.push(FieldChange::personal(
                "address",
                self.address.clone().into(),
                after.address.clone().into(),
            ));
        }
        if self.rt_id != after.rt_id {
            changes.push(FieldChange::personal(
                "rt_id",
                self.rt_id.0.to_string().into(),
                after.rt_id.0.to_string().into(),
            ));
        }
        changes
    }
}

impl StoredMember {
    fn is_active_head(&self) -> bool {
        self.state == ResidentState::Active && self.person.relationship == Relationship::Head
    }

    fn into_detail(self) -> MemberDetail {
        let person = self.person;
        MemberDetail {
            id: self.id,
            nik_masked: person.nik.as_ref().map(Number16::masked),
            nik_mismatch: self.nik_mismatch,
            state: self.state,
            name: person.name,
            sex: person.sex,
            relationship: person.relationship,
            birth_date: person.birth_date,
            birth_place: person.birth_place,
            citizenship: person.citizenship,
            religion: person.religion,
            education: person.education,
            occupation: person.occupation,
            marital_status: person.marital_status,
            reads: person.reads,
            father_name: person.father_name,
            mother_name: person.mother_name,
            notes: person.notes,
        }
    }

    fn into_input(self) -> MemberInput {
        let person = self.person;
        MemberInput {
            id: Some(self.id),
            nik: person.nik.as_ref().map(full),
            name: person.name,
            sex: person.sex,
            relationship: person.relationship,
            birth_date: person
                .birth_date
                .map(|date| date.format(&Iso8601::DATE).unwrap_or_default()),
            birth_place: person.birth_place,
            citizenship: person.citizenship,
            religion: person.religion,
            education: person.education,
            occupation: person.occupation,
            marital_status: person.marital_status,
            reads: person.reads,
            father_name: person.father_name,
            mother_name: person.mother_name,
            notes: person.notes,
        }
    }
}

impl StoredFamily {
    fn resident_ids(&self) -> Vec<ResidentId> {
        self.members.iter().map(|member| member.id).collect()
    }

    /// Whether a save would store exactly this.
    fn is_same(&self, card: &FamilyFields, members: &[Member]) -> bool {
        self.card == *card
            && self
                .members
                .iter()
                .map(|member| &member.person)
                .eq(members.iter().map(|member| &member.person))
    }

    async fn into_detail(self, conn: &mut PgConnection) -> Result<FamilyDetail, ApiError> {
        let rt = self.card.rt_id.0;
        let place = places(conn, &[rt])
            .await?
            .remove(&rt)
            .context("a Family's RT has no place")?;
        Ok(FamilyDetail {
            id: self.id,
            updated_at: self.updated_at,
            place,
            address: self.card.address,
            card_number_masked: self.card.card_number.as_ref().map(Number16::masked),
            members: self
                .members
                .into_iter()
                .map(StoredMember::into_detail)
                .collect(),
        })
    }

    fn into_input(self) -> FamilyInput {
        FamilyInput {
            id: self.id,
            updated_at: Some(self.updated_at),
            rt_id: self.card.rt_id,
            card_number: self.card.card_number.as_ref().map(full),
            address: self.card.address,
            members: self
                .members
                .into_iter()
                .map(StoredMember::into_input)
                .collect(),
        }
    }
}

fn full(number: &Number16) -> String {
    number.as_str().to_owned()
}

fn family_not_found() -> ApiError {
    ApiError::NotFound("family_not_found")
}

fn resident_not_found() -> ApiError {
    ApiError::NotFound("resident_not_found")
}

/// A number as typed; a blank one is not known yet, and `wrong` is the error
/// of one that is not 16 digits.
fn typed_number(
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
fn present(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// A birth date as typed. An impossible one, such as 31 February, is refused.
fn typed_birth_date(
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
fn checked_member(
    index: usize,
    input: MemberInput,
    today: Date,
    errors: &mut Vec<FieldError>,
) -> Member {
    let at = |field: &str| format!("members.{index}.{field}");
    let name = optional_text(&at("name"), Some(input.name), NAME_MAX, errors);
    if name.is_none() {
        errors.push(invalid(&at("name"), "required"));
    }
    if input
        .occupation
        .is_some_and(|code| Occupation::new(code).is_none())
    {
        errors.push(invalid(&at("occupation"), "invalid"));
    }
    let person = Person {
        nik: typed_number(
            input.nik.as_deref(),
            invalid(&at("nik"), "nik_format"),
            errors,
        ),
        name: name.unwrap_or_default(),
        sex: input.sex,
        relationship: input.relationship,
        birth_date: typed_birth_date(
            &at("birth_date"),
            input.birth_date.as_deref(),
            today,
            errors,
        ),
        birth_place: optional_text(&at("birth_place"), input.birth_place, NAME_MAX, errors),
        citizenship: input.citizenship,
        religion: input.religion,
        education: input.education,
        occupation: input.occupation,
        marital_status: input.marital_status,
        reads: input.reads,
        father_name: optional_text(&at("father_name"), input.father_name, NAME_MAX, errors),
        mother_name: optional_text(&at("mother_name"), input.mother_name, NAME_MAX, errors),
        notes: optional_text(&at("notes"), input.notes, NOTES_MAX, errors),
    };
    Member {
        id: input.id,
        person,
    }
}

/// Check what needs no other row. What is wrong goes to `errors`, so that the
/// form can show every mistake at once.
fn checked(
    input: FamilyInput,
    today: Date,
    errors: &mut Vec<FieldError>,
) -> (FamilyFields, Vec<Member>) {
    let card = FamilyFields {
        rt_id: input.rt_id,
        card_number: typed_number(
            input.card_number.as_deref(),
            invalid("card_number", "card_number_format"),
            errors,
        ),
        address: optional_text("address", input.address, ADDRESS_MAX, errors),
    };
    if input.members.len() > MEMBERS_MAX {
        errors.push(invalid("members", "too_many_items"));
    }
    let members: Vec<Member> = input
        .members
        .into_iter()
        .enumerate()
        .map(|(index, member)| checked_member(index, member, today, errors))
        .collect();

    let mut seen = HashSet::new();
    for (index, member) in members.iter().enumerate() {
        let Some(nik) = &member.person.nik else {
            continue;
        };
        let at = |field: &str| format!("members.{index}.{field}");
        if card.card_number.as_ref() == Some(nik) {
            errors.push(invalid(&at("nik"), "nik_is_card_number"));
        } else if !seen.insert(nik.as_str()) {
            errors.push(invalid(&at("nik"), "nik_twice"));
        }
    }
    (card, members)
}

/// Exactly one of the active members is the head (D-72). `stored` tells who
/// is no longer active; a new member is.
fn check_head(members: &[Member], stored: &[StoredMember], errors: &mut Vec<FieldError>) {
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

/// Each id names a member of the Family, once.
fn check_ids(members: &[Member], stored: &[StoredMember], errors: &mut Vec<FieldError>) {
    let mut free: HashSet<Uuid> = stored.iter().map(|member| member.id.0).collect();
    for (index, member) in members.iter().enumerate() {
        let at = |field: &str| format!("members.{index}.{field}");
        if member.id.is_some_and(|id| !free.remove(&id.0)) {
            errors.push(invalid(&at("id"), "invalid"));
        }
    }
}

/// The RT must exist and be active. Held `FOR SHARE`, which holds off its
/// deactivation until this Family is there to be seen.
async fn check_rt(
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

/// No other Family has one of these numbers, whether its people still live
/// here or not (D-72).
async fn check_numbers(
    conn: &mut PgConnection,
    family: FamilyId,
    card: &FamilyFields,
    members: &[Member],
    errors: &mut Vec<FieldError>,
) -> Result<(), ApiError> {
    if let Some(number) = &card.card_number {
        let taken = sqlx::query_scalar!(
            r#"SELECT EXISTS (
                   SELECT 1 FROM families WHERE card_number = $1 AND id <> $2
               ) AS "taken!""#,
            number.as_str(),
            family.0,
        )
        .fetch_one(&mut *conn)
        .await
        .context("looking for the card number")?;
        if taken {
            errors.push(invalid("card_number", "card_number_taken"));
        }
    }
    let niks: Vec<String> = members
        .iter()
        .filter_map(|member| member.person.nik.as_ref().map(full))
        .collect();
    let taken: HashSet<String> = sqlx::query_scalar!(
        r#"SELECT nik AS "nik!" FROM residents WHERE nik = ANY($1) AND family_id <> $2"#,
        &niks,
        family.0,
    )
    .fetch_all(conn)
    .await
    .context("looking for the NIKs")?
    .into_iter()
    .collect();
    for (index, member) in members.iter().enumerate() {
        let at = |field: &str| format!("members.{index}.{field}");
        if let Some(nik) = &member.person.nik
            && taken.contains(nik.as_str())
        {
            errors.push(invalid(&at("nik"), "nik_taken"));
        }
    }
    Ok(())
}

/// Map a unique violation to the field error the checks would have given: a
/// save that ran at the same time got there first. `position` is the place in
/// the form of the member being written.
fn taken(error: sqlx::Error, position: usize) -> ApiError {
    let at = |field: &str| format!("members.{position}.{field}");
    let found = match error
        .as_database_error()
        .and_then(sqlx::error::DatabaseError::constraint)
    {
        Some("families_card_number_key") => invalid("card_number", "card_number_taken"),
        Some("residents_nik_key") => invalid(&at("nik"), "nik_taken"),
        Some("residents_one_head_idx") => invalid("members", "head_twice"),
        _ => return error.into(),
    };
    ApiError::Validation(vec![found])
}

/// A Family and everyone recorded in it. The Family is read first, so a
/// change in between shows as an older `updated_at`, which no save accepts.
async fn read(conn: &mut PgConnection, id: FamilyId) -> Result<Option<StoredFamily>, ApiError> {
    let Some(family) = sqlx::query!(
        "SELECT card_number, rt_id, address, updated_at FROM families WHERE id = $1",
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the family")?
    else {
        return Ok(None);
    };
    let members = sqlx::query!(
        "SELECT id, position, state, nik, nik_mismatch, name, sex, relationship, birth_date,
                birth_place, citizenship, religion, education, occupation, marital_status, reads,
                father_name, mother_name, notes
         FROM residents WHERE family_id = $1 ORDER BY position, id",
        id.0
    )
    .fetch_all(conn)
    .await
    .context("reading the members")?
    .into_iter()
    .map(|row| -> anyhow::Result<StoredMember> {
        // A word of a newer release reads as not known, or as the list's own
        // "other": this release must still run after a rollback (D-50).
        Ok(StoredMember {
            id: ResidentId(row.id),
            position: row.position,
            state: ResidentState::from_db(&row.state)?,
            nik_mismatch: row.nik_mismatch,
            person: Person {
                nik: row.nik.as_deref().and_then(Number16::parse),
                name: row.name,
                sex: Sex::from_word(&row.sex).context("unknown stored sex")?,
                relationship: Relationship::from_word(&row.relationship)
                    .unwrap_or(Relationship::Other),
                birth_date: row.birth_date,
                birth_place: row.birth_place,
                citizenship: row.citizenship.as_deref().and_then(Citizenship::from_word),
                religion: row.religion.as_deref().and_then(Religion::from_word),
                education: row.education.as_deref().and_then(Education::from_word),
                occupation: row
                    .occupation
                    .filter(|code| Occupation::new(*code).is_some()),
                marital_status: row
                    .marital_status
                    .as_deref()
                    .and_then(MaritalStatus::from_word),
                reads: row.reads.as_deref().and_then(Reads::from_word),
                father_name: row.father_name,
                mother_name: row.mother_name,
                notes: row.notes,
            },
        })
    })
    .collect::<anyhow::Result<_>>()?;
    Ok(Some(StoredFamily {
        id,
        updated_at: family.updated_at,
        card: FamilyFields {
            rt_id: RegionUnitId(family.rt_id),
            card_number: family.card_number.as_deref().and_then(Number16::parse),
            address: family.address,
        },
        members,
    }))
}

/// A Family, locked with its members until the transaction ends.
async fn lock(conn: &mut PgConnection, id: FamilyId) -> Result<StoredFamily, ApiError> {
    sqlx::query_scalar!("SELECT id FROM families WHERE id = $1 FOR UPDATE", id.0)
        .fetch_optional(&mut *conn)
        .await
        .context("locking the family")?
        .ok_or_else(family_not_found)?;
    read(conn, id).await?.ok_or_else(family_not_found)
}

/// Write one member at their place on the card, new or not.
async fn save_member(
    conn: &mut PgConnection,
    family: FamilyId,
    index: usize,
    position: i16,
    member: &Member,
) -> Result<ResidentId, ApiError> {
    let person = &member.person;
    let id = sqlx::query_scalar!(
        "INSERT INTO residents
             (id, family_id, position, nik, nik_mismatch, name, sex, relationship, birth_date,
              birth_place, citizenship, religion, education, occupation, marital_status, reads,
              father_name, mother_name, notes)
         VALUES (COALESCE($1, uuidv7()), $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14,
                 $15, $16, $17, $18, $19)
         ON CONFLICT (id) DO UPDATE SET
             position = excluded.position, nik = excluded.nik,
             nik_mismatch = excluded.nik_mismatch, name = excluded.name, sex = excluded.sex,
             relationship = excluded.relationship, birth_date = excluded.birth_date,
             birth_place = excluded.birth_place, citizenship = excluded.citizenship,
             religion = excluded.religion, education = excluded.education,
             occupation = excluded.occupation, marital_status = excluded.marital_status,
             reads = excluded.reads, father_name = excluded.father_name,
             mother_name = excluded.mother_name, notes = excluded.notes
         RETURNING id",
        member.id.map(|id| id.0),
        family.0,
        position,
        person.nik.as_ref().map(Number16::as_str),
        person.nik_mismatch(),
        person.name,
        person.sex.as_str(),
        person.relationship.as_str(),
        person.birth_date,
        person.birth_place,
        person.citizenship.map(Citizenship::as_str),
        person.religion.map(Religion::as_str),
        person.education.map(Education::as_str),
        person.occupation,
        person.marital_status.map(MaritalStatus::as_str),
        person.reads.map(Reads::as_str),
        person.father_name,
        person.mother_name,
        person.notes,
    )
    .fetch_one(conn)
    .await
    .map_err(|error| taken(error, index))?;
    Ok(ResidentId(id))
}

/// The place of each member on the card, from 1.
fn numbered<T>(members: &[T]) -> impl Iterator<Item = (usize, i16, &T)> {
    members
        .iter()
        .enumerate()
        .zip(1_i16..)
        .map(|((index, member), position)| (index, position, member))
}

/// Append an entry about a Family. The summary never says whose (D-69).
async fn record_family(
    conn: &mut PgConnection,
    actor: UserId,
    action: AuditAction,
    id: FamilyId,
    summary: &str,
    changes: Vec<FieldChange>,
    residents: &[ResidentId],
) -> Result<(), ApiError> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: "family",
            object_id: id.0.to_string(),
            summary: summary.to_owned(),
            changes,
            residents,
        },
    )
    .await?;
    Ok(())
}

/// Append an entry about one Resident, which carries no other's id, so that
/// nobody's history shows another member (D-94).
async fn record_resident(
    conn: &mut PgConnection,
    actor: UserId,
    action: AuditAction,
    id: ResidentId,
    summary: &str,
    changes: Vec<FieldChange>,
) -> Result<(), ApiError> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: "resident",
            object_id: id.0.to_string(),
            summary: summary.to_owned(),
            changes,
            residents: &[id],
        },
    )
    .await?;
    Ok(())
}

/// Move the token of every form that shows one of these Families.
async fn touch(conn: &mut PgConnection, families: &[FamilyId]) -> Result<(), ApiError> {
    let ids: Vec<Uuid> = families.iter().map(|family| family.0).collect();
    sqlx::query!(
        "UPDATE families SET updated_at = clock_timestamp() WHERE id = ANY($1)",
        &ids
    )
    .execute(conn)
    .await
    .context("touching the families")?;
    Ok(())
}

fn valid(errors: Vec<FieldError>) -> Result<(), ApiError> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// A Family with its numbers masked.
///
/// # Errors
/// 404 `family_not_found`.
pub async fn get(db: &PgPool, id: FamilyId) -> Result<FamilyDetail, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let family = read(&mut conn, id).await?.ok_or_else(family_not_found)?;
    family.into_detail(&mut conn).await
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
    check_ids(&members, &[], &mut errors);
    check_head(&members, &[], &mut errors);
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
    let saved = lock(&mut tx, id).await?.into_detail(&mut tx).await?;
    tx.commit().await.context("committing the family")?;
    Ok(Creation::New(saved))
}

/// Replace a Family with what the form holds. A member left out is deleted.
/// A form that changes nothing leaves no trace.
///
/// # Errors
/// 404 `family_not_found`; 409 `stale_write` when `updated_at` is not the
/// stored one, or `population_locked`; 422 `validation_failed`; 403
/// `resident_data_mode_mismatch`.
pub async fn update(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    today: Date,
    id: FamilyId,
    input: FamilyInput,
) -> Result<FamilyDetail, ApiError> {
    let updated_at = input.updated_at;
    let mut errors = Vec::new();
    if input.id != id {
        errors.push(invalid("id", "invalid"));
    }
    if updated_at.is_none() {
        errors.push(invalid("updated_at", "required"));
    }
    let (card, members) = checked(input, today, &mut errors);

    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    check_rt(&mut tx, card.rt_id, &mut errors).await?;
    let before = lock(&mut tx, id).await?;
    if updated_at.is_some_and(|updated_at| updated_at != before.updated_at) {
        return Err(ApiError::Conflict("stale_write"));
    }
    check_ids(&members, &before.members, &mut errors);
    check_head(&members, &before.members, &mut errors);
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
    let saved = lock(&mut tx, id).await?.into_detail(&mut tx).await?;
    tx.commit().await.context("committing the family")?;
    Ok(saved)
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
            && stored.position == position
            && stored.person == member.person
        {
            residents.push(stored.id);
            continue;
        }
        let id = save_member(conn, before.id, index, position, member).await?;
        residents.push(id);
        match stored.map(|stored| stored.person.changes(&member.person)) {
            None => {
                any = true;
                record_resident(
                    conn,
                    actor,
                    AuditAction::Create,
                    id,
                    "Created resident",
                    Vec::new(),
                )
                .await?;
            }
            Some(changes) if !changes.is_empty() => {
                any = true;
                record_resident(
                    conn,
                    actor,
                    AuditAction::Update,
                    id,
                    "Updated resident",
                    changes,
                )
                .await?;
            }
            // Only the place on the card moved: to close a gap, or because
            // of a new order, which is told below.
            Some(_) => {}
        }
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
pub async fn delete(db: &PgPool, mode: Mode, actor: UserId, id: FamilyId) -> Result<(), ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    let family = lock(&mut tx, id).await?;
    sqlx::query!("DELETE FROM residents WHERE family_id = $1", id.0)
        .execute(&mut *tx)
        .await
        .context("deleting the members")?;
    delete_family(&mut tx, actor, id, &family.resident_ids()).await?;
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

/// A Family with its full numbers, for its form. It leaves an Audit Entry,
/// and works on a locked Baseline.
///
/// # Errors
/// 404 `family_not_found`.
pub async fn reveal(db: &PgPool, actor: UserId, id: FamilyId) -> Result<FamilyInput, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let family = read(&mut tx, id).await?.ok_or_else(family_not_found)?;
    record_family(
        &mut tx,
        actor,
        AuditAction::Reveal,
        id,
        "Revealed the numbers of a family",
        Vec::new(),
        &family.resident_ids(),
    )
    .await?;
    tx.commit().await.context("committing the reveal")?;
    Ok(family.into_input())
}

/// The Family a Resident belongs to.
async fn family_of(conn: &mut PgConnection, id: ResidentId) -> Result<FamilyId, ApiError> {
    let family = sqlx::query_scalar!("SELECT family_id FROM residents WHERE id = $1", id.0)
        .fetch_optional(conn)
        .await
        .context("reading the resident's family")?
        .ok_or_else(resident_not_found)?;
    Ok(FamilyId(family))
}

/// A Resident out of their Family's detail.
fn resident_in(family: FamilyDetail, id: ResidentId) -> Result<ResidentDetail, ApiError> {
    let resident = family
        .members
        .iter()
        .find(|member| member.id == id)
        .cloned()
        .ok_or_else(resident_not_found)?;
    Ok(ResidentDetail { resident, family })
}

/// One Resident with their Family, numbers masked.
///
/// # Errors
/// 404 `resident_not_found`.
pub async fn resident(db: &PgPool, id: ResidentId) -> Result<ResidentDetail, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let family = family_of(&mut conn, id).await?;
    let family = read(&mut conn, family)
        .await?
        .ok_or_else(resident_not_found)?;
    resident_in(family.into_detail(&mut conn).await?, id)
}

/// The full numbers of one Resident. It leaves an Audit Entry, and works on a
/// locked Baseline.
///
/// # Errors
/// 404 `resident_not_found`.
pub async fn reveal_resident(
    db: &PgPool,
    actor: UserId,
    id: ResidentId,
) -> Result<ResidentNumbers, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let numbers = sqlx::query_as!(
        ResidentNumbers,
        "SELECT r.nik, f.card_number
         FROM residents r JOIN families f ON f.id = r.family_id WHERE r.id = $1",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("reading the numbers")?
    .ok_or_else(resident_not_found)?;
    record_resident(
        &mut tx,
        actor,
        AuditAction::Reveal,
        id,
        "Revealed the numbers of a resident",
        Vec::new(),
    )
    .await?;
    tx.commit().await.context("committing the reveal")?;
    Ok(numbers)
}

/// Move one Resident to another Family, as its last member. The Family they
/// leave is deleted when nobody is recorded in it any more.
///
/// # Errors
/// 404 `resident_not_found`; 409 `head_must_stay` for the head of others who
/// stay, `stale_write` when `updated_at` is not that of the Family they leave,
/// or `population_locked`; 422 `validation_failed` (field `family_id`, codes
/// `family_not_found`, `invalid`, `too_many_items`; field `relationship`,
/// codes `head_twice`, `head_missing`); 403 `resident_data_mode_mismatch`.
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
    // Both at once and by id, so two transfers cannot wait for each other.
    sqlx::query_scalar!(
        "SELECT id FROM families WHERE id = ANY($1) ORDER BY id FOR UPDATE",
        &[from.0, to.0]
    )
    .fetch_all(&mut *tx)
    .await
    .context("locking the families")?;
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
    let saved = lock(&mut tx, to).await?.into_detail(&mut tx).await?;
    tx.commit().await.context("committing the transfer")?;
    resident_in(saved, id)
}

/// What the screens show of each of `families`: its head and its place.
///
/// # Errors
/// Fails when a query fails.
pub async fn refs(
    conn: &mut PgConnection,
    families: &[FamilyId],
) -> anyhow::Result<HashMap<Uuid, FamilyRef>> {
    let ids: Vec<Uuid> = families.iter().map(|family| family.0).collect();
    let rows = sqlx::query!(
        r#"SELECT f.id, f.rt_id, h.name AS "head_name?"
           FROM families f
           LEFT JOIN residents h
               ON h.family_id = f.id AND h.relationship = 'head' AND h.state = 'active'
           WHERE f.id = ANY($1)"#,
        &ids
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the families")?;
    let rts: Vec<Uuid> = rows.iter().map(|row| row.rt_id).collect();
    let places = places(conn, &rts).await?;
    rows.into_iter()
        .map(|row| {
            let place = places
                .get(&row.rt_id)
                .cloned()
                .context("a Family's RT has no place")?;
            Ok((
                row.id,
                FamilyRef {
                    id: FamilyId(row.id),
                    head_name: row.head_name,
                    place,
                },
            ))
        })
        .collect()
}

/// The Families that already have a card number, a NIK, or someone with the
/// same name and birth date. An incomplete number finds nothing, so that a
/// masked one cannot be guessed digit by digit (D-75).
///
/// # Errors
/// 422 `validation_failed` (field `birth_date`, code `invalid`).
pub async fn lookup(db: &PgPool, input: LookupInput) -> Result<LookupResult, ApiError> {
    let number = |text: &Option<String>| {
        present(text.as_deref())
            .and_then(Number16::parse)
            .map(|number| full(&number))
    };
    let birth_date = present(input.birth_date.as_deref())
        .map(|text| Date::parse(text, &Iso8601::DATE))
        .transpose()
        .map_err(|_| ApiError::Validation(vec![invalid("birth_date", "invalid")]))?;
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let found = sqlx::query!(
        r#"SELECT 1 AS "kind!", id AS "family_id!" FROM families WHERE card_number = $1
           UNION
           SELECT 2, family_id FROM residents WHERE nik = $2
           UNION
           SELECT 3, family_id FROM residents
           WHERE pranata_unaccent(lower(name)) = pranata_unaccent(lower($3)) AND birth_date = $4
           ORDER BY 1, 2"#,
        number(&input.card_number),
        number(&input.nik),
        present(input.name.as_deref()),
        birth_date,
    )
    .fetch_all(&mut *conn)
    .await
    .context("looking up the families")?;
    let found: Vec<(MatchKind, FamilyId)> = found
        .into_iter()
        .map(|row| {
            let kind = match row.kind {
                1 => MatchKind::CardNumber,
                2 => MatchKind::Nik,
                _ => MatchKind::NameAndBirthDate,
            };
            (kind, FamilyId(row.family_id))
        })
        .filter(|(_, family)| Some(*family) != input.except_family)
        .collect();
    let ids: Vec<FamilyId> = found.iter().map(|(_, family)| *family).collect();
    let refs = refs(&mut conn, &ids).await?;
    Ok(LookupResult {
        matches: found
            .into_iter()
            .filter_map(|(kind, family)| {
                let family = refs.get(&family.0).cloned()?;
                Some(LookupMatch { kind, family })
            })
            .collect(),
    })
}
