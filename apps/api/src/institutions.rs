//! Institutions: Village bodies outside the government (BPD, LPM, PKK, `BUMDes`)
//! and their ordered members (D-35). Every write holds its change, Audit Entry
//! and cache purge job in one transaction and returns the job's id. Writes lock
//! the Village row first, so they are serialised and number positions safely.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{InstitutionId, UserId},
    jobs::{self, Job},
    ordering,
};

const NAME_MAX: usize = 150;
const ABBREVIATION_MAX: usize = 20;
const DESCRIPTION_MAX: usize = 1000;
const MEMBERS_MAX: usize = 100;
const MEMBER_FIELD_MAX: usize = 100;
const OBJECT_TYPE: &str = "institution";

/// One member of an Institution. None of them signs letters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Member {
    /// Trimmed, 1 to 100 characters.
    pub name: String,
    /// The post held in the Institution, trimmed, 1 to 100 characters.
    pub role: String,
}

/// An Institution as the admin screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Institution {
    pub id: InstitutionId,
    pub name: String,
    pub abbreviation: Option<String>,
    pub description: Option<String>,
    /// In the order the Institution lists them.
    pub members: Vec<Member>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// A new Institution, placed after the others.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewInstitution {
    /// Trimmed, 1 to 150 characters, unique ignoring case.
    pub name: String,
    /// At most 20 characters, or `null` for none.
    pub abbreviation: Option<String>,
    /// At most 1000 characters, or `null` for none.
    pub description: Option<String>,
    /// At most 100 members, in display order.
    pub members: Vec<Member>,
}

/// The whole Institution as an Administrator edited it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InstitutionUpdate {
    pub name: String,
    pub abbreviation: Option<String>,
    pub description: Option<String>,
    /// Replaces the whole ordered member list.
    pub members: Vec<Member>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The complete list of Institution ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct InstitutionOrder {
    pub ids: Vec<Uuid>,
}

/// An Institution on the public government page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicInstitution {
    pub name: String,
    pub abbreviation: Option<String>,
    pub description: Option<String>,
    pub members: Vec<Member>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    name: String,
    abbreviation: Option<String>,
    description: Option<String>,
    members: Vec<Member>,
}

/// The validated, trimmed fields of a write.
struct Fields {
    name: String,
    abbreviation: Option<String>,
    description: Option<String>,
    members: Vec<Member>,
}

fn not_found() -> ApiError {
    ApiError::NotFound("institution_not_found")
}

fn invalid(field: &str, code: &str) -> FieldError {
    FieldError {
        field: field.to_owned(),
        code: code.to_owned(),
    }
}

/// Trim an optional text; blank means none.
fn optional(text: Option<String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

fn validated(
    name: &str,
    abbreviation: Option<String>,
    description: Option<String>,
    members: Vec<Member>,
) -> Result<Fields, ApiError> {
    let mut errors = Vec::new();
    let name = name.trim().to_owned();
    if !(1..=NAME_MAX).contains(&name.chars().count()) {
        errors.push(invalid("name", "name_length"));
    }
    let abbreviation = optional(abbreviation);
    if abbreviation
        .as_ref()
        .is_some_and(|text| text.chars().count() > ABBREVIATION_MAX)
    {
        errors.push(invalid("abbreviation", "text_too_long"));
    }
    let description = optional(description);
    if description
        .as_ref()
        .is_some_and(|text| text.chars().count() > DESCRIPTION_MAX)
    {
        errors.push(invalid("description", "text_too_long"));
    }
    let members: Vec<Member> = members
        .into_iter()
        .map(|member| Member {
            name: member.name.trim().to_owned(),
            role: member.role.trim().to_owned(),
        })
        .collect();
    if members.len() > MEMBERS_MAX {
        errors.push(invalid("members", "too_many_items"));
    }
    if members
        .iter()
        .any(|member| member.name.is_empty() || member.role.is_empty())
    {
        errors.push(invalid("members", "required"));
    }
    if members.iter().any(|member| {
        member.name.chars().count() > MEMBER_FIELD_MAX
            || member.role.chars().count() > MEMBER_FIELD_MAX
    }) {
        errors.push(invalid("members", "text_too_long"));
    }
    if errors.is_empty() {
        Ok(Fields {
            name,
            abbreviation,
            description,
            members,
        })
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// Map a unique violation on the name to the problem it means.
fn taken(error: sqlx::Error) -> ApiError {
    let is_name = error.as_database_error().is_some_and(|error| {
        error.is_unique_violation() && error.constraint() == Some("institutions_name_key")
    });
    if is_name {
        ApiError::Conflict("institution_name_taken")
    } else {
        ApiError::from(error)
    }
}

async fn enqueue_purge(conn: &mut PgConnection) -> Result<i64, ApiError> {
    Ok(jobs::enqueue(conn, Job::PurgePublicCache, OffsetDateTime::now_utc()).await?)
}

/// Serialises writes. Taken before any Institution row.
async fn lock_village(conn: &mut PgConnection) -> Result<(), ApiError> {
    sqlx::query_scalar!("SELECT id FROM village WHERE id = 1 FOR UPDATE")
        .fetch_optional(conn)
        .await
        .context("locking the village")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    Ok(())
}

/// The members of the given Institutions, in order, keyed by Institution.
async fn members_of(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, Vec<Member>>, ApiError> {
    let rows = sqlx::query!(
        "SELECT institution_id, name, role FROM institution_members
         WHERE institution_id = ANY($1) ORDER BY institution_id, position",
        ids
    )
    .fetch_all(conn)
    .await
    .context("reading the members")?;
    let mut members: std::collections::HashMap<Uuid, Vec<Member>> =
        std::collections::HashMap::new();
    for row in rows {
        members.entry(row.institution_id).or_default().push(Member {
            name: row.name,
            role: row.role,
        });
    }
    Ok(members)
}

async fn replace_members(
    conn: &mut PgConnection,
    id: Uuid,
    members: &[Member],
) -> Result<(), ApiError> {
    sqlx::query!(
        "DELETE FROM institution_members WHERE institution_id = $1",
        id
    )
    .execute(&mut *conn)
    .await
    .context("clearing the members")?;
    let numbers: Vec<i32> = (0..).take(members.len()).collect();
    let names: Vec<String> = members.iter().map(|m| m.name.clone()).collect();
    let roles: Vec<String> = members.iter().map(|m| m.role.clone()).collect();
    sqlx::query!(
        "INSERT INTO institution_members (institution_id, position, name, role)
         SELECT $1, t.position, t.name, t.role
         FROM unnest($2::int[], $3::text[], $4::text[]) AS t(position, name, role)",
        id,
        &numbers,
        &names,
        &roles,
    )
    .execute(conn)
    .await
    .context("saving the members")?;
    Ok(())
}

async fn detail(conn: &mut PgConnection, id: Uuid) -> Result<Institution, ApiError> {
    let row = sqlx::query!(
        "SELECT id, name, abbreviation, description, updated_at
         FROM institutions WHERE id = $1",
        id
    )
    .fetch_one(&mut *conn)
    .await
    .context("reading the institution")?;
    let members = members_of(conn, &[id])
        .await?
        .remove(&id)
        .unwrap_or_default();
    Ok(Institution {
        id: InstitutionId(row.id),
        name: row.name,
        abbreviation: row.abbreviation,
        description: row.description,
        members,
        updated_at: row.updated_at,
    })
}

/// Every Institution, in the order the Village lists them.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(db: &PgPool) -> Result<Vec<Institution>, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let rows = sqlx::query!(
        "SELECT id, name, abbreviation, description, updated_at
         FROM institutions ORDER BY position, id"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the institutions")?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut members = members_of(&mut conn, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|row| Institution {
            id: InstitutionId(row.id),
            name: row.name,
            abbreviation: row.abbreviation,
            description: row.description,
            members: members.remove(&row.id).unwrap_or_default(),
            updated_at: row.updated_at,
        })
        .collect())
}

/// The Institutions of the public government page, in order.
///
/// # Errors
/// Fails when reading fails.
pub async fn public(db: &PgPool) -> Result<Vec<PublicInstitution>, ApiError> {
    Ok(list(db)
        .await?
        .into_iter()
        .map(|institution| PublicInstitution {
            name: institution.name,
            abbreviation: institution.abbreviation,
            description: institution.description,
            members: institution.members,
        })
        .collect())
}

/// Add an Institution after the others.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length`; fields
/// `abbreviation` and `description`, code `text_too_long`; field `members`,
/// codes `too_many_items`, `required`, `text_too_long`); 409
/// `institution_name_taken`; 404 `village_not_initialized`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: NewInstitution,
) -> Result<(Institution, i64), ApiError> {
    let fields = validated(
        &input.name,
        input.abbreviation,
        input.description,
        input.members,
    )?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let id = sqlx::query_scalar!(
        "INSERT INTO institutions (name, abbreviation, description, position)
         VALUES ($1, $2, $3, (SELECT COALESCE(MAX(position), 0) + 1 FROM institutions))
         RETURNING id",
        fields.name,
        fields.abbreviation,
        fields.description,
    )
    .fetch_one(&mut *tx)
    .await
    .map_err(taken)?;
    replace_members(&mut tx, id, &fields.members).await?;
    let created = detail(&mut tx, id).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary: format!("Created institution {}", created.name),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the institution")?;
    Ok((created, job))
}

/// Replace an Institution's fields and its whole ordered member list.
///
/// # Errors
/// 422 `validation_failed` as for [`create`]; 404 `institution_not_found`; 409
/// `institution_name_taken` or `stale_write` when `updated_at` is not the
/// stored one.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: InstitutionId,
    input: InstitutionUpdate,
) -> Result<(Institution, i64), ApiError> {
    let fields = validated(
        &input.name,
        input.abbreviation,
        input.description,
        input.members,
    )?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let before = detail_locked(&mut tx, id).await?;
    if before.updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    sqlx::query!(
        "UPDATE institutions
         SET name = $2, abbreviation = $3, description = $4, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        fields.name,
        fields.abbreviation,
        fields.description,
    )
    .execute(&mut *tx)
    .await
    .map_err(taken)?;
    replace_members(&mut tx, id.0, &fields.members).await?;
    let after = detail(&mut tx, id.0).await?;
    let changes = audit::diff(
        &Tracked {
            name: before.name,
            abbreviation: before.abbreviation,
            description: before.description,
            members: before.members,
        },
        &Tracked {
            name: fields.name,
            abbreviation: fields.abbreviation,
            description: fields.description,
            members: fields.members,
        },
    );
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated institution {}", after.name),
            changes,
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the institution")?;
    Ok((after, job))
}

/// The Institution as stored, or 404.
async fn detail_locked(
    conn: &mut PgConnection,
    id: InstitutionId,
) -> Result<Institution, ApiError> {
    sqlx::query_scalar!("SELECT id FROM institutions WHERE id = $1 FOR UPDATE", id.0)
        .fetch_optional(&mut *conn)
        .await
        .context("locking the institution")?
        .ok_or_else(not_found)?;
    detail(conn, id.0).await
}

/// Delete an Institution and its members.
///
/// # Errors
/// 404 `institution_not_found`.
pub async fn delete(db: &PgPool, actor: UserId, id: InstitutionId) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let name = sqlx::query_scalar!(
        "DELETE FROM institutions WHERE id = $1 RETURNING name",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("deleting the institution")?
    .ok_or_else(not_found)?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Deleted institution {name}"),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// Put the Institutions in the submitted order.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current Institutions.
pub async fn reorder(db: &PgPool, actor: UserId, ids: &[Uuid]) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = sqlx::query_scalar!("SELECT id FROM institutions ORDER BY position, id")
        .fetch_all(&mut *tx)
        .await
        .context("reading the institutions")?;
    ordering::check_order(ids, &current)?;
    let numbers: Vec<i32> = (0..).take(ids.len()).collect();
    sqlx::query!(
        "UPDATE institutions SET position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE institutions.id = t.id",
        ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the institutions")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Institutions reordered".to_owned(),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(job)
}
