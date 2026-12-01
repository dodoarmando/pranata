//! Landmarks: places of public interest on the village map. Deactivated, never
//! deleted (D-21). Every write holds its change, Audit Entry and cache purge
//! job in one transaction and returns the job's id; writes lock the Village row
//! first, so they are serialised and number positions safely.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::boundary::{inside_indonesia, latitude_in_box, longitude_in_box};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{LandmarkId, UserId},
    jobs::{self, Job},
    ordering,
};

const NAME_MAX: usize = 100;
const OBJECT_TYPE: &str = "landmark";

/// What a Landmark is, for the map's icon and filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LandmarkCategory {
    Education,
    Health,
    Worship,
    Government,
    Sport,
    Market,
    Tourism,
    Other,
}

impl LandmarkCategory {
    fn as_str(self) -> &'static str {
        match self {
            Self::Education => "education",
            Self::Health => "health",
            Self::Worship => "worship",
            Self::Government => "government",
            Self::Sport => "sport",
            Self::Market => "market",
            Self::Tourism => "tourism",
            Self::Other => "other",
        }
    }

    fn from_db(value: &str) -> anyhow::Result<Self> {
        Ok(match value {
            "education" => Self::Education,
            "health" => Self::Health,
            "worship" => Self::Worship,
            "government" => Self::Government,
            "sport" => Self::Sport,
            "market" => Self::Market,
            "tourism" => Self::Tourism,
            "other" => Self::Other,
            other => anyhow::bail!("unknown stored landmark category {other}"),
        })
    }
}

/// A Landmark as the admin screen and the public map show it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
pub struct Landmark {
    pub id: LandmarkId,
    pub name: String,
    pub category: LandmarkCategory,
    /// WGS 84 decimal degrees.
    pub latitude: f64,
    /// WGS 84 decimal degrees.
    pub longitude: f64,
    pub is_active: bool,
}

/// A new Landmark, placed after the others.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewLandmark {
    /// Trimmed, 1 to 100 characters.
    pub name: String,
    pub category: LandmarkCategory,
    /// -12 to 7.
    pub latitude: f64,
    /// 94 to 142.
    pub longitude: f64,
}

/// The fields of a Landmark an Administrator changes; absent ones stay.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LandmarkUpdate {
    pub name: Option<String>,
    pub category: Option<LandmarkCategory>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// The complete list of Landmark ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LandmarkOrder {
    pub ids: Vec<Uuid>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    name: String,
    category: LandmarkCategory,
    latitude: f64,
    longitude: f64,
    is_active: bool,
}

impl From<&Landmark> for Tracked {
    fn from(landmark: &Landmark) -> Self {
        Self {
            name: landmark.name.clone(),
            category: landmark.category,
            latitude: landmark.latitude,
            longitude: landmark.longitude,
            is_active: landmark.is_active,
        }
    }
}

fn not_found() -> ApiError {
    ApiError::NotFound("landmark_not_found")
}

fn invalid(field: &str, code: &str) -> FieldError {
    FieldError {
        field: field.to_owned(),
        code: code.to_owned(),
    }
}

/// A trimmed name of 1 to 100 characters.
fn checked_name(name: &str) -> Option<String> {
    let name = name.trim();
    (1..=NAME_MAX)
        .contains(&name.chars().count())
        .then(|| name.to_owned())
}

/// Landmarks in the order the Village lists them.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(db: &PgPool, only_active: bool) -> Result<Vec<Landmark>, ApiError> {
    let rows = sqlx::query!(
        "SELECT id, name, category, latitude, longitude, is_active
         FROM landmarks WHERE is_active OR NOT $1 ORDER BY position, id",
        only_active
    )
    .fetch_all(db)
    .await
    .context("reading the landmarks")?;
    rows.into_iter()
        .map(|row| {
            Ok(Landmark {
                id: LandmarkId(row.id),
                name: row.name,
                category: LandmarkCategory::from_db(&row.category)?,
                latitude: row.latitude,
                longitude: row.longitude,
                is_active: row.is_active,
            })
        })
        .collect::<anyhow::Result<_>>()
        .map_err(ApiError::from)
}

async fn enqueue_purge(conn: &mut PgConnection) -> Result<i64, ApiError> {
    Ok(jobs::enqueue(conn, Job::PurgePublicCache, OffsetDateTime::now_utc()).await?)
}

/// Serialises writes. Taken before any Landmark row.
async fn lock_village(conn: &mut PgConnection) -> Result<(), ApiError> {
    sqlx::query_scalar!("SELECT id FROM village WHERE id = 1 FOR UPDATE")
        .fetch_optional(conn)
        .await
        .context("locking the village")?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    Ok(())
}

/// The Landmark as stored, locked, or 404.
async fn locked(conn: &mut PgConnection, id: LandmarkId) -> Result<Landmark, ApiError> {
    let row = sqlx::query!(
        "SELECT id, name, category, latitude, longitude, is_active
         FROM landmarks WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("locking the landmark")?
    .ok_or_else(not_found)?;
    Ok(Landmark {
        id: LandmarkId(row.id),
        name: row.name,
        category: LandmarkCategory::from_db(&row.category)?,
        latitude: row.latitude,
        longitude: row.longitude,
        is_active: row.is_active,
    })
}

/// Add a Landmark after the others.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length`) or
/// `outside_indonesia`; 404 `village_not_initialized`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: NewLandmark,
) -> Result<(Landmark, i64), ApiError> {
    let Some(name) = checked_name(&input.name) else {
        return Err(ApiError::Validation(vec![invalid("name", "name_length")]));
    };
    if !inside_indonesia(input.latitude, input.longitude) {
        return Err(ApiError::Unprocessable("outside_indonesia"));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let id = sqlx::query_scalar!(
        "INSERT INTO landmarks (name, category, latitude, longitude, position)
         VALUES ($1, $2, $3, $4, (SELECT COALESCE(MAX(position), 0) + 1 FROM landmarks))
         RETURNING id",
        name,
        input.category.as_str(),
        input.latitude,
        input.longitude,
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the landmark")?;
    let created = Landmark {
        id: LandmarkId(id),
        name,
        category: input.category,
        latitude: input.latitude,
        longitude: input.longitude,
        is_active: true,
    };
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: id.to_string(),
            summary: format!("Created landmark {}", created.name),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the landmark")?;
    Ok((created, job))
}

/// Save a changed Landmark, record it and queue the purge.
async fn save(
    mut tx: sqlx::Transaction<'_, sqlx::Postgres>,
    actor: UserId,
    before: &Landmark,
    after: Landmark,
    action: AuditAction,
    summary: String,
) -> Result<(Landmark, i64), ApiError> {
    sqlx::query!(
        "UPDATE landmarks
         SET name = $2, category = $3, latitude = $4, longitude = $5, is_active = $6
         WHERE id = $1",
        after.id.0,
        after.name,
        after.category.as_str(),
        after.latitude,
        after.longitude,
        after.is_active,
    )
    .execute(&mut *tx)
    .await
    .context("saving the landmark")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: OBJECT_TYPE,
            object_id: after.id.0.to_string(),
            summary,
            changes: audit::diff(&Tracked::from(before), &Tracked::from(&after)),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the landmark")?;
    Ok((after, job))
}

/// Change the given fields of a Landmark.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length`) or
/// `outside_indonesia`; 404 `landmark_not_found`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: LandmarkId,
    input: LandmarkUpdate,
) -> Result<(Landmark, i64), ApiError> {
    let name = input
        .name
        .as_deref()
        .map(|name| checked_name(name).ok_or_else(|| invalid("name", "name_length")))
        .transpose()
        .map_err(|error| ApiError::Validation(vec![error]))?;
    if input.latitude.is_some_and(|v| !latitude_in_box(v))
        || input.longitude.is_some_and(|v| !longitude_in_box(v))
    {
        return Err(ApiError::Unprocessable("outside_indonesia"));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let before = locked(&mut tx, id).await?;
    let after = Landmark {
        id,
        name: name.unwrap_or_else(|| before.name.clone()),
        category: input.category.unwrap_or(before.category),
        latitude: input.latitude.unwrap_or(before.latitude),
        longitude: input.longitude.unwrap_or(before.longitude),
        is_active: before.is_active,
    };
    let summary = format!("Updated landmark {}", after.name);
    save(tx, actor, &before, after, AuditAction::Update, summary).await
}

/// Hide or show a Landmark on the public map.
///
/// # Errors
/// 404 `landmark_not_found`.
pub async fn set_active(
    db: &PgPool,
    actor: UserId,
    id: LandmarkId,
    is_active: bool,
) -> Result<(Landmark, i64), ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let before = locked(&mut tx, id).await?;
    let after = Landmark {
        is_active,
        ..before.clone()
    };
    let (action, verb) = if is_active {
        (AuditAction::Reactivate, "Reactivated")
    } else {
        (AuditAction::Deactivate, "Deactivated")
    };
    let summary = format!("{verb} landmark {}", after.name);
    save(tx, actor, &before, after, action, summary).await
}

/// Put the Landmarks, active or not, in the submitted order.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current Landmarks.
pub async fn reorder(db: &PgPool, actor: UserId, ids: &[Uuid]) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = sqlx::query_scalar!("SELECT id FROM landmarks ORDER BY position, id")
        .fetch_all(&mut *tx)
        .await
        .context("reading the landmarks")?;
    ordering::check_order(ids, &current)?;
    let numbers: Vec<i32> = (0..).take(ids.len()).collect();
    sqlx::query!(
        "UPDATE landmarks SET position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE landmarks.id = t.id",
        ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the landmarks")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Landmarks reordered".to_owned(),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(job)
}
