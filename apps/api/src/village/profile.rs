//! Editing the Village overview and hero photo (D-12, D-35).

use anyhow::Context;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::writes::{self, Outcome, invalid};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::UserId,
    media::{self, MediaRef},
    rich_text::{self, RichTextError},
};

/// Most missions a Village may list.
const MISSIONS_MAX: usize = 20;
const MISSION_MAX: usize = 300;
const VISION_MAX: usize = 500;
const YEAR_MIN: i16 = 2000;
const YEAR_MAX: i16 = 2100;

/// The years the Village's medium-term plan (`RPJMDes`) covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct RpjmdesPeriod {
    /// First year, 2000 to 2100.
    pub start: i16,
    /// Last year, not before `start`, at most 2100.
    pub end: i16,
}

impl RpjmdesPeriod {
    /// The period a row stores, `None` when either year is missing.
    #[must_use]
    pub fn from_columns(start: Option<i16>, end: Option<i16>) -> Option<Self> {
        Some(Self {
            start: start?,
            end: end?,
        })
    }
}

/// Missions as the `missions` column stores them.
///
/// # Errors
/// Fails when the stored value is not a list of strings.
pub fn missions_from_column(value: Value) -> anyhow::Result<Vec<String>> {
    serde_json::from_value(value).context("stored missions are not a list of strings")
}

/// What an Administrator edits.
#[derive(Debug, Serialize, ToSchema)]
pub struct Profile {
    /// `ProseMirror` document; `null` when there is no overview.
    #[schema(value_type = Option<Object>)]
    pub overview: Option<Value>,
    pub hero: Option<MediaRef>,
    pub vision: Option<String>,
    /// In the order the Village lists them.
    pub missions: Vec<String>,
    pub rpjmdes: Option<RpjmdesPeriod>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Keeps a missing key an error: `null` clears a field, absence is a mistake.
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}

/// The edit an Administrator submits.
#[derive(Debug, Deserialize, ToSchema)]
pub struct ProfileUpdate {
    /// New overview, or `null` to clear it.
    #[serde(deserialize_with = "present")]
    #[schema(value_type = Option<Object>, required = true)]
    pub overview: Option<Value>,
    /// A ready image asset, or `null` for no hero photo.
    #[serde(deserialize_with = "present")]
    #[schema(required = true)]
    pub hero_asset_id: Option<Uuid>,
    /// At most 500 characters, or `null` for none.
    #[serde(deserialize_with = "present")]
    #[schema(required = true)]
    pub vision: Option<String>,
    /// At most 20 missions of 1 to 300 characters each, in display order.
    pub missions: Vec<String>,
    /// The `RPJMDes` years, or `null` for none.
    #[serde(deserialize_with = "present")]
    #[schema(required = true)]
    pub rpjmdes: Option<RpjmdesPeriod>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    overview: Option<Value>,
    hero_asset_id: Option<Uuid>,
    vision: Option<String>,
    missions: Vec<String>,
    rpjmdes: Option<RpjmdesPeriod>,
}

/// The validated vision, missions and period.
struct Validated {
    vision: Option<String>,
    missions: Vec<String>,
    rpjmdes: Option<RpjmdesPeriod>,
}

fn validated(input: &ProfileUpdate) -> Result<Validated, ApiError> {
    let mut errors = Vec::new();
    let vision = input
        .vision
        .as_deref()
        .map(str::trim)
        .filter(|vision| !vision.is_empty())
        .map(str::to_owned);
    if vision
        .as_ref()
        .is_some_and(|vision| vision.chars().count() > VISION_MAX)
    {
        errors.push(invalid("vision", "text_too_long"));
    }

    let missions: Vec<String> = input
        .missions
        .iter()
        .map(|mission| mission.trim().to_owned())
        .collect();
    if missions.len() > MISSIONS_MAX {
        errors.push(invalid("missions", "too_many_items"));
    }
    if missions.iter().any(String::is_empty) {
        errors.push(invalid("missions", "required"));
    }
    if missions
        .iter()
        .any(|mission| mission.chars().count() > MISSION_MAX)
    {
        errors.push(invalid("missions", "text_too_long"));
    }

    if input
        .rpjmdes
        .is_some_and(|p| p.start < YEAR_MIN || p.end < p.start || p.end > YEAR_MAX)
    {
        errors.push(invalid("rpjmdes", "period_invalid"));
    }
    if errors.is_empty() {
        Ok(Validated {
            vision,
            missions,
            rpjmdes: input.rpjmdes,
        })
    } else {
        Err(ApiError::Validation(errors))
    }
}

async fn hero_ref(db: &PgPool, hero: Option<Uuid>) -> anyhow::Result<Option<MediaRef>> {
    let Some(id) = hero else {
        return Ok(None);
    };
    Ok(media::refs(db, &[id]).await?.remove(&id))
}

/// The profile as the editor sees it.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
pub async fn get(db: &PgPool) -> Result<Profile, ApiError> {
    let row = sqlx::query!(
        "SELECT overview, hero_asset_id, vision, missions, rpjmdes_start, rpjmdes_end, updated_at
         FROM village WHERE id = 1"
    )
    .fetch_optional(db)
    .await
    .context("reading the village profile")?
    .ok_or(ApiError::NotFound("village_not_initialized"))?;
    Ok(Profile {
        hero: hero_ref(db, row.hero_asset_id).await?,
        overview: row.overview,
        vision: row.vision,
        missions: missions_from_column(row.missions)?,
        rpjmdes: RpjmdesPeriod::from_columns(row.rpjmdes_start, row.rpjmdes_end),
        updated_at: row.updated_at,
    })
}

fn overview_error(error: RichTextError) -> ApiError {
    let code = match error {
        RichTextError::NotADocument => "overview_invalid",
        RichTextError::TooLarge => "overview_too_large",
    };
    ApiError::Validation(vec![FieldError {
        field: "overview".to_owned(),
        code: code.to_owned(),
    }])
}

/// The hero must be an image that finished processing.
async fn ensure_hero_ready(conn: &mut PgConnection, id: Uuid) -> Result<(), ApiError> {
    let ready = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM media_assets
               WHERE id = $1 AND kind = 'image' AND status = 'ready'
           ) AS "ready!""#,
        id
    )
    .fetch_one(conn)
    .await
    .context("checking the hero asset")?;
    if ready {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("hero_not_ready"))
    }
}

/// Replace the overview, hero photo, vision, missions and `RPJMDes` period. One transaction holds the update, its
/// Audit Entry and the cache purge job; the job's id is returned with the
/// profile. Values equal to the stored ones change and record nothing.
///
/// # Errors
/// 422 for an invalid overview (`overview_invalid`, `overview_too_large`),
/// vision, missions (`required`, `text_too_long`, `too_many_items`) or period
/// (`period_invalid`), or a hero that is not a ready image (`hero_not_ready`); 409 `stale_write` when
/// `updated_at` is not the stored one; 404 `village_not_initialized`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    input: ProfileUpdate,
) -> Result<Outcome<Profile>, ApiError> {
    let overview = input
        .overview
        .as_ref()
        .map(|value| rich_text::validate(value).map(rich_text::RichTextDoc::into_value))
        .transpose()
        .map_err(overview_error)?;
    let new = validated(&input)?;

    let mut tx = db.begin().await.context("starting transaction")?;
    // Lock the row so the audited "before" is the state this update replaces.
    let before = sqlx::query!(
        "SELECT overview, hero_asset_id, vision, missions, rpjmdes_start, rpjmdes_end,
                updated_at
         FROM village WHERE id = 1 FOR UPDATE"
    )
    .fetch_optional(&mut *tx)
    .await
    .context("reading the village profile")?
    .ok_or(ApiError::NotFound("village_not_initialized"))?;

    // Stale before any domain rule: a newer edit is reported as such.
    if before.updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }

    if let Some(hero) = input.hero_asset_id {
        ensure_hero_ready(&mut tx, hero).await?;
    }

    let changes = audit::diff(
        &Tracked {
            overview: before.overview,
            hero_asset_id: before.hero_asset_id,
            vision: before.vision,
            missions: missions_from_column(before.missions)?,
            rpjmdes: RpjmdesPeriod::from_columns(before.rpjmdes_start, before.rpjmdes_end),
        },
        &Tracked {
            overview: overview.clone(),
            hero_asset_id: input.hero_asset_id,
            vision: new.vision.clone(),
            missions: new.missions.clone(),
            rpjmdes: new.rpjmdes,
        },
    );
    if changes.is_empty() {
        // Nothing was written; end the transaction to release the row lock.
        tx.commit()
            .await
            .context("ending the profile transaction")?;
        let profile = Profile {
            hero: hero_ref(db, input.hero_asset_id).await?,
            overview,
            vision: new.vision,
            missions: new.missions,
            rpjmdes: new.rpjmdes,
            updated_at: before.updated_at,
        };
        return Ok(Outcome::Unchanged(profile));
    }

    let updated_at = sqlx::query_scalar!(
        "UPDATE village
         SET overview = $1, hero_asset_id = $2, vision = $3, missions = $4,
             rpjmdes_start = $5, rpjmdes_end = $6, updated_at = clock_timestamp()
         WHERE id = 1 AND updated_at = $7
         RETURNING updated_at",
        overview,
        input.hero_asset_id,
        new.vision,
        serde_json::to_value(&new.missions).context("encoding the missions")?,
        new.rpjmdes.map(|p| p.start),
        new.rpjmdes.map(|p| p.end),
        input.updated_at,
    )
    .fetch_optional(&mut *tx)
    .await
    .context("updating the village profile")?
    .ok_or(ApiError::Conflict("stale_write"))?;

    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Village profile updated".to_owned(),
            changes,
        },
    )
    .await?;
    let purge_job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the profile update")?;

    let profile = Profile {
        hero: hero_ref(db, input.hero_asset_id).await?,
        overview,
        vision: new.vision,
        missions: new.missions,
        rpjmdes: new.rpjmdes,
        updated_at,
    };
    Ok(Outcome::Changed {
        value: profile,
        purge_job: Some(purge_job),
    })
}
