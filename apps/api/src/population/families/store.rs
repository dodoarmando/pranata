//! How a Family, its members and their Audit Entries are stored.

use crate::population::summaries::Summary;
use anyhow::Context;
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use time::Date;
use uuid::Uuid;

use super::{
    FamilyFields, Member, Person, ResidentState, StoredFamily, StoredMember,
    check::{elsewhere, taken},
    family_not_found,
};
use crate::{
    ApiError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{FamilyId, RegionUnitId, ResidentId, UserId},
    population::{
        lists::{
            Citizenship, Education, MaritalStatus, Occupation, Reads, Relationship, Religion, Sex,
        },
        numbers::Number16,
    },
};

/// A transaction that reads everything as it stood at one moment.
pub(in crate::population) async fn snapshot(
    db: &PgPool,
) -> Result<Transaction<'static, Postgres>, ApiError> {
    Ok(db
        .begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
        .await
        .context("starting a snapshot")?)
}

/// What this release knows a stored value as; `field` goes to `unknown` when it
/// does not know the value.
fn known<S, T>(
    field: &'static str,
    stored: Option<S>,
    unknown: &mut Vec<&'static str>,
    read: impl FnOnce(&S) -> Option<T>,
) -> Option<T> {
    let value = read(&stored?);
    if value.is_none() {
        unknown.push(field);
    }
    value
}

/// A Family and everyone recorded in it, without those whose entry was voided:
/// nothing but their changes tells of them. The Family is read first, so a
/// change in between shows as an older `updated_at`, which no save accepts.
pub(in crate::population) async fn read(
    conn: &mut PgConnection,
    id: FamilyId,
) -> Result<Option<StoredFamily>, ApiError> {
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
                father_name, mother_name, notes, sex_corrected_on, citizenship_corrected_on
         FROM residents WHERE family_id = $1 AND NOT entry_voided ORDER BY position, id",
        id.0
    )
    .fetch_all(conn)
    .await
    .context("reading the members")?
    .into_iter()
    .map(|row| -> anyhow::Result<StoredMember> {
        // A word of a newer release reads as not known, or as the list's own
        // "other": this release must still run after a rollback (D-50).
        let mut unknown_fields = Vec::new();
        let person = Person {
            nik: row.nik.as_deref().and_then(Number16::parse),
            name: row.name,
            sex: Sex::from_word(&row.sex).context("unknown stored sex")?,
            relationship: Relationship::from_word(&row.relationship).unwrap_or(Relationship::Other),
            birth_date: row.birth_date,
            birth_place: row.birth_place,
            citizenship: known(
                "citizenship",
                row.citizenship,
                &mut unknown_fields,
                |word| Citizenship::from_word(word),
            ),
            religion: known("religion", row.religion, &mut unknown_fields, |word| {
                Religion::from_word(word)
            }),
            education: known("education", row.education, &mut unknown_fields, |word| {
                Education::from_word(word)
            }),
            occupation: known("occupation", row.occupation, &mut unknown_fields, |code| {
                Occupation::new(*code).map(Occupation::code)
            }),
            marital_status: known(
                "marital_status",
                row.marital_status,
                &mut unknown_fields,
                |word| MaritalStatus::from_word(word),
            ),
            reads: known("reads", row.reads, &mut unknown_fields, |word| {
                Reads::from_word(word)
            }),
            father_name: row.father_name,
            mother_name: row.mother_name,
            notes: row.notes,
        };
        Ok(StoredMember {
            id: ResidentId(row.id),
            position: row.position,
            state: ResidentState::from_db(&row.state)?,
            nik_mismatch: row.nik_mismatch,
            unknown_fields,
            sex_corrected_on: row.sex_corrected_on,
            citizenship_corrected_on: row.citizenship_corrected_on,
            person,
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
pub(in crate::population) async fn lock(
    conn: &mut PgConnection,
    id: FamilyId,
) -> Result<StoredFamily, ApiError> {
    sqlx::query_scalar!("SELECT id FROM families WHERE id = $1 FOR UPDATE", id.0)
        .fetch_optional(&mut *conn)
        .await
        .context("locking the family")?
        .ok_or_else(family_not_found)?;
    read(conn, id).await?.ok_or_else(family_not_found)
}

/// Lock Families until the transaction ends, by id. One that does not exist is
/// left out.
pub(in crate::population) async fn lock_all(
    conn: &mut PgConnection,
    families: &[FamilyId],
) -> Result<(), ApiError> {
    let ids: Vec<Uuid> = families.iter().map(|family| family.0).collect();
    sqlx::query_scalar!(
        "SELECT id FROM families WHERE id = ANY($1) ORDER BY id FOR UPDATE",
        &ids
    )
    .fetch_all(conn)
    .await
    .context("locking the families")?;
    Ok(())
}

/// Write one member at their place on the card, new or not. A person of
/// another Family is never written over: `check_elsewhere` cannot see one whose
/// save still runs, and the insert that waited for it then writes nothing.
pub(in crate::population) async fn save_member(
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
         WHERE residents.family_id = excluded.family_id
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
    .fetch_optional(conn)
    .await
    .map_err(|error| taken(error, index))?
    .ok_or_else(|| ApiError::Validation(vec![elsewhere(index)]))?;
    Ok(ResidentId(id))
}

/// Remember that the sex or citizenship of someone recorded before is another
/// one since `today`: the recap counts them under it from then on (D-81).
pub(in crate::population) async fn date_corrections(
    conn: &mut PgConnection,
    id: ResidentId,
    before: &Person,
    after: &Person,
    today: Date,
) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE residents
         SET sex_corrected_on = CASE WHEN $2 THEN $4 ELSE sex_corrected_on END,
             citizenship_corrected_on = CASE WHEN $3 THEN $4 ELSE citizenship_corrected_on END
         WHERE id = $1 AND ($2 OR $3)",
        id.0,
        before.sex != after.sex,
        before.citizenship != after.citizenship,
        today,
    )
    .execute(conn)
    .await
    .context("dating the corrections")?;
    Ok(())
}

/// Move a member who did not change to another place on the card. Nothing else
/// of the row is written: this release may have read a word of a newer one as
/// not known.
pub(super) async fn move_member(
    conn: &mut PgConnection,
    id: ResidentId,
    position: i16,
) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE residents SET position = $2 WHERE id = $1",
        id.0,
        position
    )
    .execute(conn)
    .await
    .context("moving the member on the card")?;
    Ok(())
}

/// The place of each member on the card, from 1.
pub(super) fn numbered<T>(members: &[T]) -> impl Iterator<Item = (usize, i16, &T)> {
    members
        .iter()
        .enumerate()
        .zip(1_i16..)
        .map(|((index, member), position)| (index, position, member))
}

/// `places` in their order, each above the one before it. One that is so already
/// stays as it is.
pub(in crate::population) fn apart(places: impl IntoIterator<Item = i16>) -> Vec<i16> {
    let mut last = 0;
    places
        .into_iter()
        .map(|place| {
            last = place.max(last + 1);
            last
        })
        .collect()
}

/// The first place on a card for whoever enters after the lock: above everyone
/// on it and every place that the void of a change gives back.
pub(in crate::population) async fn free_place(
    conn: &mut PgConnection,
    family: FamilyId,
) -> Result<i16, ApiError> {
    let last = sqlx::query_scalar!(
        r#"SELECT COALESCE(max(position), 0::smallint) AS "last!"
           FROM (SELECT position FROM residents WHERE family_id = $1
                 UNION ALL
                 SELECT r.position_before
                 FROM population_change_residents r
                 JOIN population_changes c ON c.id = r.change_id
                 WHERE r.family_before = $1 AND c.voided_at IS NULL) used"#,
        family.0
    )
    .fetch_one(conn)
    .await
    .context("looking for a free place on the card")?;
    Ok(last + 1)
}

/// Append an entry about a Family. The summary never says whose (D-69).
pub(in crate::population) async fn record_family(
    conn: &mut PgConnection,
    actor: UserId,
    action: AuditAction,
    id: FamilyId,
    summary: Summary,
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
            summary: summary.text().to_owned(),
            changes,
            residents,
        },
    )
    .await?;
    Ok(())
}

/// Append an entry about one Resident, which carries no other's id, so that
/// nobody's history shows another member (D-94).
pub(in crate::population) async fn record_resident(
    conn: &mut PgConnection,
    actor: UserId,
    action: AuditAction,
    id: ResidentId,
    summary: Summary,
    changes: Vec<FieldChange>,
) -> Result<(), ApiError> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: "resident",
            object_id: id.0.to_string(),
            summary: summary.text().to_owned(),
            changes,
            residents: &[id],
        },
    )
    .await?;
    Ok(())
}

/// Move the token of every form that shows one of these Families.
pub(in crate::population) async fn touch(
    conn: &mut PgConnection,
    families: &[FamilyId],
) -> Result<(), ApiError> {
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
