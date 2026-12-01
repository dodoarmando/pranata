//! Landmarks: places of public interest on the village map. Deactivated, never
//! deleted (D-21). Every write holds its change, Audit Entry and cache purge
//! job in one transaction and returns the job's id; writes lock the Village row
//! first, so they are serialised and number positions safely.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

use crate::{ApiError, ids::LandmarkId};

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
