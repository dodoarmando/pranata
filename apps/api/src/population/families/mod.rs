//! Families and their Residents (D-72, D-73). A Family is read and written
//! with its members as one thing: one write path, one `updated_at`, one form.
//! Here are its types and how it is read; [`save`] tells how writers lock.

use super::events::{self, PersonEvent};
use super::summaries::{REVEALED_FAMILY, REVEALED_RESIDENT};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;

use super::{
    Place,
    lists::{Citizenship, Education, MaritalStatus, Reads, Relationship, Religion, Sex},
    numbers::{self, Number16},
    places,
};
use crate::{
    ApiError,
    audit::{self, AuditAction, FieldChange},
    content::iso_date_opt,
    ids::{FamilyId, RegionUnitId, ResidentId, UserId},
};

pub(in crate::population) mod check;
mod lookup;
mod save;
pub(in crate::population) mod store;

pub use lookup::{FoundResident, LookupInput, LookupMatch, LookupResult, MatchKind, lookup, refs};
pub use save::{Creation, DeleteInput, TransferInput, create, delete, transfer, update};
pub(in crate::population) use store::snapshot;
use store::{read, record_family, record_resident};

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
    /// The client makes it up once per person, as it does for the Family, so
    /// that no save has to guess who is who: an id that nobody has is a new
    /// person's. `null` lets the server make one.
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
    /// The word stored in the database.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Died => "died",
            Self::Left => "left",
        }
    }

    pub(in crate::population) fn from_db(value: &str) -> anyhow::Result<Self> {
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
    /// The fields that read as `null` here though they hold a value, which a
    /// newer release wrote.
    pub unknown_fields: Vec<&'static str>,
}

/// One Resident and the Family they belong to.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct ResidentDetail {
    pub resident: MemberDetail,
    pub family: FamilyDetail,
    /// Their events and moves since the lock (D-94), by date, voided ones
    /// included.
    pub events: Vec<PersonEvent>,
}

/// The full numbers of one Resident.
#[derive(Debug, Serialize, ToSchema)]
pub struct ResidentNumbers {
    pub nik: Option<String>,
    /// Of the Family they belong to.
    pub card_number: Option<String>,
}

/// The Family's own fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::population) struct FamilyFields {
    pub(in crate::population) rt_id: RegionUnitId,
    pub(in crate::population) card_number: Option<Number16>,
    pub(in crate::population) address: Option<String>,
}

/// The fields of one person. What the Audit Log records of a change is this,
/// serialized, without the NIK.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(in crate::population) struct Person {
    #[serde(skip)]
    pub(in crate::population) nik: Option<Number16>,
    pub(in crate::population) name: String,
    pub(in crate::population) sex: Sex,
    pub(in crate::population) relationship: Relationship,
    #[serde(serialize_with = "iso_date_opt")]
    pub(in crate::population) birth_date: Option<Date>,
    pub(in crate::population) birth_place: Option<String>,
    pub(in crate::population) citizenship: Option<Citizenship>,
    pub(in crate::population) religion: Option<Religion>,
    pub(in crate::population) education: Option<Education>,
    pub(in crate::population) occupation: Option<i16>,
    pub(in crate::population) marital_status: Option<MaritalStatus>,
    pub(in crate::population) reads: Option<Reads>,
    pub(in crate::population) father_name: Option<String>,
    pub(in crate::population) mother_name: Option<String>,
    pub(in crate::population) notes: Option<String>,
}

/// A member as submitted, checked.
pub(in crate::population) struct Member {
    pub(in crate::population) id: Option<ResidentId>,
    pub(in crate::population) person: Person,
}

/// A member as stored.
#[derive(Clone)]
pub(in crate::population) struct StoredMember {
    pub(in crate::population) id: ResidentId,
    pub(in crate::population) position: i16,
    pub(in crate::population) state: ResidentState,
    nik_mismatch: bool,
    /// The fields of `person` whose stored value this release does not know.
    unknown_fields: Vec<&'static str>,
    /// When each was last corrected after the lock.
    pub(in crate::population) sex_corrected_on: Option<Date>,
    pub(in crate::population) citizenship_corrected_on: Option<Date>,
    pub(in crate::population) person: Person,
}

/// A Family as stored.
pub(in crate::population) struct StoredFamily {
    pub(in crate::population) id: FamilyId,
    pub(in crate::population) updated_at: OffsetDateTime,
    pub(in crate::population) card: FamilyFields,
    pub(in crate::population) members: Vec<StoredMember>,
}

impl Person {
    pub(in crate::population) fn nik_mismatch(&self) -> bool {
        self.nik.as_ref().is_some_and(|nik| {
            let differs = numbers::mismatch(nik, self.birth_date, self.sex);
            differs.birth_date || differs.sex
        })
    }

    /// What changed, for the Audit Log.
    pub(in crate::population) fn changes(&self, after: &Self) -> Vec<FieldChange> {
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
    pub(in crate::population) fn is_active(&self) -> bool {
        self.state == ResidentState::Active
    }

    pub(in crate::population) fn is_active_head(&self) -> bool {
        self.is_active() && self.person.relationship == Relationship::Head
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
            unknown_fields: self.unknown_fields,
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

    /// Whether a save would store exactly this, the people included. A member
    /// without an id can be anyone with the same fields.
    fn is_same(&self, card: &FamilyFields, members: &[Member]) -> bool {
        self.card == *card
            && self.members.len() == members.len()
            && self.members.iter().zip(members).all(|(stored, member)| {
                member.id.is_none_or(|id| id == stored.id) && stored.person == member.person
            })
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

pub(in crate::population) fn family_not_found() -> ApiError {
    ApiError::NotFound("family_not_found")
}

fn resident_not_found() -> ApiError {
    ApiError::NotFound("resident_not_found")
}

/// A Family with its numbers masked.
///
/// # Errors
/// 404 `family_not_found`.
pub async fn get(db: &PgPool, id: FamilyId) -> Result<FamilyDetail, ApiError> {
    let mut tx = snapshot(db).await?;
    let family = read(&mut tx, id).await?.ok_or_else(family_not_found)?;
    family.into_detail(&mut tx).await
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
        REVEALED_FAMILY,
        Vec::new(),
        &family.resident_ids(),
    )
    .await?;
    tx.commit().await.context("committing the reveal")?;
    Ok(family.into_input())
}

/// One Resident with everything recorded about them, full numbers included,
/// for the print they ask for (D-94). The caller records it.
pub(in crate::population) struct Whole {
    pub(in crate::population) card: FamilyFields,
    pub(in crate::population) person: Person,
    pub(in crate::population) state: ResidentState,
    /// The fields that hold a word of a newer release.
    pub(in crate::population) unknown_fields: Vec<&'static str>,
}

/// # Errors
/// 404 `resident_not_found`.
pub(in crate::population) async fn whole(
    conn: &mut PgConnection,
    id: ResidentId,
) -> Result<Whole, ApiError> {
    let family = family_of(conn, id).await?;
    let family = read(conn, family).await?.ok_or_else(resident_not_found)?;
    let member = family
        .members
        .into_iter()
        .find(|member| member.id == id)
        .ok_or_else(resident_not_found)?;
    Ok(Whole {
        card: family.card,
        person: member.person,
        state: member.state,
        unknown_fields: member.unknown_fields,
    })
}

/// The Family a Resident belongs to. Someone whose entry was voided is not
/// found.
pub(in crate::population) async fn family_of(
    conn: &mut PgConnection,
    id: ResidentId,
) -> Result<FamilyId, ApiError> {
    let family = sqlx::query_scalar!(
        "SELECT family_id FROM residents WHERE id = $1 AND NOT entry_voided",
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("reading the resident's family")?
    .ok_or_else(resident_not_found)?;
    Ok(FamilyId(family))
}

/// A Resident out of their Family's detail.
async fn resident_in(
    conn: &mut PgConnection,
    family: FamilyDetail,
    id: ResidentId,
) -> Result<ResidentDetail, ApiError> {
    let resident = family
        .members
        .iter()
        .find(|member| member.id == id)
        .cloned()
        .ok_or_else(resident_not_found)?;
    let events = events::of(conn, id).await?;
    Ok(ResidentDetail {
        resident,
        family,
        events,
    })
}

/// One Resident with their Family, numbers masked.
///
/// # Errors
/// 404 `resident_not_found`.
pub async fn resident(db: &PgPool, id: ResidentId) -> Result<ResidentDetail, ApiError> {
    let mut tx = snapshot(db).await?;
    let family = family_of(&mut tx, id).await?;
    let family = read(&mut tx, family)
        .await?
        .ok_or_else(resident_not_found)?;
    let family = family.into_detail(&mut tx).await?;
    resident_in(&mut tx, family, id).await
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
         FROM residents r JOIN families f ON f.id = r.family_id
         WHERE r.id = $1 AND NOT r.entry_voided",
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
        REVEALED_RESIDENT,
        Vec::new(),
    )
    .await?;
    tx.commit().await.context("committing the reveal")?;
    Ok(numbers)
}
