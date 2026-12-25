//! Officials: the people who hold, or held, a Position (D-21, D-35). Every
//! write holds its change, Audit Entry and cache purge job in one transaction
//! and returns the job's id.

use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{invalid, tenures};
use crate::writes::{Outcome, enqueue_purge};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{OfficialId, UserId},
    media::{self, MediaRef},
};

const NAME_MAX: usize = 100;
const NIPD_MAX: usize = 30;
const OBJECT_TYPE: &str = "official";

/// The fields of an Official an Administrator submits.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct OfficialInput {
    /// Trimmed, 1 to 100 characters.
    pub name: String,
    /// Trimmed, at most 30 characters; empty or `null` for none.
    pub nipd: Option<String>,
    /// A ready image asset, or `null` for no photo.
    pub photo_asset_id: Option<Uuid>,
}

/// An Official as the Government screen lists them.
#[derive(Debug, Serialize, ToSchema)]
pub struct OfficialSummary {
    pub id: OfficialId,
    pub name: String,
    pub nipd: Option<String>,
    pub photo: Option<MediaRef>,
    pub is_active: bool,
    /// Titles of the Positions the Official holds now.
    pub positions: Vec<String>,
    /// The User linked to the Official, if any.
    pub user: Option<LinkedUser>,
}

/// The User an Official is linked to.
#[derive(Debug, Serialize, ToSchema)]
pub struct LinkedUser {
    #[schema(value_type = uuid::Uuid)]
    pub id: UserId,
    pub username: String,
    pub display_name: String,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    name: String,
    nipd: Option<String>,
    photo_asset_id: Option<Uuid>,
}

struct Row {
    id: Uuid,
    name: String,
    nipd: Option<String>,
    photo_asset_id: Option<Uuid>,
    is_active: bool,
}

impl Row {
    fn tracked(&self) -> Tracked {
        Tracked {
            name: self.name.clone(),
            nipd: self.nipd.clone(),
            photo_asset_id: self.photo_asset_id,
        }
    }
}

struct Valid {
    name: String,
    nipd: Option<String>,
}

fn validated(input: &OfficialInput) -> Result<Valid, ApiError> {
    let name = input.name.trim();
    if !(1..=NAME_MAX).contains(&name.chars().count()) {
        return Err(invalid("name", "name_length"));
    }
    let nipd = input
        .nipd
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if nipd.is_some_and(|nipd| nipd.chars().count() > NIPD_MAX) {
        return Err(invalid("nipd", "text_too_long"));
    }
    Ok(Valid {
        name: name.to_owned(),
        nipd: nipd.map(str::to_owned),
    })
}

fn not_found() -> ApiError {
    ApiError::NotFound("official_not_found")
}

/// The Official, locked until the transaction ends.
async fn lock(conn: &mut PgConnection, id: OfficialId) -> Result<Row, ApiError> {
    sqlx::query_as!(
        Row,
        "SELECT id, name, nipd, photo_asset_id, is_active
         FROM officials WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("locking the official")?
    .ok_or_else(not_found)
}

async fn ensure_photo_ready(conn: &mut PgConnection, photo: Option<Uuid>) -> Result<(), ApiError> {
    let Some(photo) = photo else {
        return Ok(());
    };
    let ready = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM media_assets
               WHERE id = $1 AND kind = 'image' AND status = 'ready'
           ) AS "ready!""#,
        photo
    )
    .fetch_one(conn)
    .await
    .context("checking the photo asset")?;
    if ready {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("photo_not_ready"))
    }
}

async fn summaries(db: &PgPool, rows: Vec<Row>) -> Result<Vec<OfficialSummary>, ApiError> {
    let photos: Vec<Uuid> = rows.iter().filter_map(|row| row.photo_asset_id).collect();
    let mut refs = media::refs(db, &photos).await?;
    let mut titles = tenures::held_titles(db).await?;
    let ids: Vec<Uuid> = rows.iter().map(|row| row.id).collect();
    let mut users: HashMap<Uuid, LinkedUser> = sqlx::query!(
        r#"SELECT o.id AS official_id, u.id AS "user_id: UserId", u.username, u.display_name
           FROM officials o JOIN users u ON u.id = o.user_id
           WHERE o.id = ANY($1)"#,
        &ids
    )
    .fetch_all(db)
    .await
    .context("reading the linked users")?
    .into_iter()
    .map(|row| {
        (
            row.official_id,
            LinkedUser {
                id: row.user_id,
                username: row.username,
                display_name: row.display_name,
            },
        )
    })
    .collect();
    Ok(rows
        .into_iter()
        .map(|row| OfficialSummary {
            id: OfficialId(row.id),
            photo: row.photo_asset_id.and_then(|id| refs.remove(&id)),
            name: row.name,
            nipd: row.nipd,
            is_active: row.is_active,
            positions: titles.remove(&row.id).unwrap_or_default(),
            user: users.remove(&row.id),
        })
        .collect())
}

async fn summary(db: &PgPool, row: Row) -> Result<OfficialSummary, ApiError> {
    let mut list = summaries(db, vec![row]).await?;
    list.pop()
        .ok_or_else(|| anyhow::anyhow!("one row gave no summary").into())
}

/// Every Official: active first, then by name.
///
/// # Errors
/// Fails when a query fails.
pub async fn list(db: &PgPool) -> Result<Vec<OfficialSummary>, ApiError> {
    let rows = sqlx::query_as!(
        Row,
        "SELECT id, name, nipd, photo_asset_id, is_active FROM officials
         ORDER BY is_active DESC, lower(name), id"
    )
    .fetch_all(db)
    .await
    .context("reading the officials")?;
    summaries(db, rows).await
}

/// Add an Official.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length`; field `nipd`,
/// code `text_too_long`) or `photo_not_ready`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: &OfficialInput,
) -> Result<(OfficialSummary, i64), ApiError> {
    let valid = validated(input)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    ensure_photo_ready(&mut tx, input.photo_asset_id).await?;
    let row = sqlx::query_as!(
        Row,
        "INSERT INTO officials (name, nipd, photo_asset_id) VALUES ($1, $2, $3)
         RETURNING id, name, nipd, photo_asset_id, is_active",
        valid.name,
        valid.nipd,
        input.photo_asset_id,
    )
    .fetch_one(&mut *tx)
    .await
    .context("inserting the official")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: row.id.to_string(),
            summary: format!("Created official {}", row.name),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the official")?;
    Ok((summary(db, row).await?, job))
}

/// Replace an Official's name, NIPD and photo.
///
/// # Errors
/// 422 `validation_failed` or `photo_not_ready`; 404 `official_not_found`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: OfficialId,
    input: &OfficialInput,
) -> Result<Outcome<OfficialSummary>, ApiError> {
    let valid = validated(input)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let before = lock(&mut tx, id).await?;
    ensure_photo_ready(&mut tx, input.photo_asset_id).await?;
    let changes = audit::diff(
        &before.tracked(),
        &Tracked {
            name: valid.name.clone(),
            nipd: valid.nipd.clone(),
            photo_asset_id: input.photo_asset_id,
        },
    );
    if changes.is_empty() {
        return unchanged(db, tx, before).await;
    }
    let after = sqlx::query_as!(
        Row,
        "UPDATE officials SET name = $2, nipd = $3, photo_asset_id = $4
         WHERE id = $1
         RETURNING id, name, nipd, photo_asset_id, is_active",
        id.0,
        valid.name,
        valid.nipd,
        input.photo_asset_id,
    )
    .fetch_one(&mut *tx)
    .await
    .context("updating the official")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated official {}", after.name),
            changes,
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the official")?;
    Ok(Outcome::Changed {
        value: summary(db, after).await?,
        purge_job: Some(job),
    })
}

/// Deactivate an Official who holds no Position.
///
/// # Errors
/// 404 `official_not_found`; 409 `official_has_active_tenure`.
pub async fn deactivate(
    db: &PgPool,
    actor: UserId,
    id: OfficialId,
) -> Result<Outcome<OfficialSummary>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let official = lock(&mut tx, id).await?;
    if !official.is_active {
        return unchanged(db, tx, official).await;
    }
    let holds = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM tenures WHERE official_id = $1 AND ends_on IS NULL
           ) AS "holds!""#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("checking the Tenures")?;
    if holds {
        return Err(ApiError::Conflict("official_has_active_tenure"));
    }
    set_active(db, tx, actor, id, false).await
}

/// Reactivate an Official.
///
/// # Errors
/// 404 `official_not_found`.
pub async fn reactivate(
    db: &PgPool,
    actor: UserId,
    id: OfficialId,
) -> Result<Outcome<OfficialSummary>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let official = lock(&mut tx, id).await?;
    if official.is_active {
        return unchanged(db, tx, official).await;
    }
    set_active(db, tx, actor, id, true).await
}

/// The Official as it stands, for a write that changed nothing.
async fn unchanged(
    db: &PgPool,
    tx: sqlx::Transaction<'_, sqlx::Postgres>,
    official: Row,
) -> Result<Outcome<OfficialSummary>, ApiError> {
    tx.commit()
        .await
        .context("ending the official transaction")?;
    Ok(Outcome::Unchanged(summary(db, official).await?))
}

async fn set_active(
    db: &PgPool,
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    actor: UserId,
    id: OfficialId,
    active: bool,
) -> Result<Outcome<OfficialSummary>, ApiError> {
    let row = sqlx::query_as!(
        Row,
        "UPDATE officials SET is_active = $2 WHERE id = $1
         RETURNING id, name, nipd, photo_asset_id, is_active",
        id.0,
        active
    )
    .fetch_one(&mut *tx)
    .await
    .context("changing the activity")?;
    let (action, verb) = if active {
        (AuditAction::Reactivate, "Reactivated")
    } else {
        (AuditAction::Deactivate, "Deactivated")
    };
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("{verb} official {}", row.name),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the official")?;
    Ok(Outcome::Changed {
        value: summary(db, row).await?,
        purge_job: Some(job),
    })
}
