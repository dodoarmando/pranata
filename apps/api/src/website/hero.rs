//! The Home Hero: photo, heading, lead and an optional button at the top of
//! the home page. The photo stays in `village.hero_asset_id`, where release
//! N-1 reads it (D-50).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{clean, ensure_image_ready};
use crate::writes::{self, Outcome, invalid};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::UserId,
    media::{self, MediaRef},
    quick_links::is_site_path,
    village::settings::https_url,
};

const HEADING_MAX: usize = 120;
const LEAD_MAX: usize = 300;
const LABEL_MAX: usize = 30;
const TARGET_MAX: usize = 500;

/// The Home Hero as an Administrator edits it.
#[derive(Debug, Serialize, ToSchema)]
pub struct HomeHero {
    /// `null` when there is no photo, or it is not processed yet.
    pub photo: Option<MediaRef>,
    pub heading: Option<String>,
    pub lead: Option<String>,
    pub button_label: Option<String>,
    /// A path of the public site or an `https` address.
    pub button_target: Option<String>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Every field of the Home Hero. The nullable fields are required too:
/// `null` clears one, a missing key is a 422 (`required`), so a partial body
/// never resets a field.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HomeHeroUpdate {
    /// A ready image asset, or `null` for no photo.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<Uuid>, required = true)]
    pub photo_asset_id: Option<Option<Uuid>>,
    /// Trimmed, at most 120 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub heading: Option<Option<String>>,
    /// Trimmed, at most 300 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub lead: Option<Option<String>>,
    /// At most 30 characters; set together with `button_target` or not at all.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub button_label: Option<Option<String>>,
    /// A site path (starts with `/`) or an `https` address, at most 500
    /// characters; set together with `button_label` or not at all.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub button_target: Option<Option<String>>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The button of the public Home Hero.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PublicHeroButton {
    pub label: String,
    /// A path of the public site or an `https` address.
    pub target: String,
}

/// The Home Hero on the public home page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, ToSchema)]
pub struct PublicHomeHero {
    pub photo: Option<MediaRef>,
    pub heading: Option<String>,
    pub lead: Option<String>,
    /// `null` unless both the label and the target are set.
    pub button: Option<PublicHeroButton>,
}

impl PublicHomeHero {
    /// The hero a `village` row stores.
    #[must_use]
    pub fn from_columns(photo: Option<MediaRef>, stored: Stored) -> Self {
        let button = stored
            .button_label
            .zip(stored.button_target)
            .map(|(label, target)| PublicHeroButton { label, target });
        Self {
            photo,
            heading: stored.heading,
            lead: stored.lead,
            button,
        }
    }
}

/// The text columns of the Home Hero.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Stored {
    pub heading: Option<String>,
    pub lead: Option<String>,
    pub button_label: Option<String>,
    pub button_target: Option<String>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    photo_asset_id: Option<Uuid>,
    #[serde(flatten)]
    stored: Stored,
}

async fn photo_ref(db: &PgPool, photo: Option<Uuid>) -> anyhow::Result<Option<MediaRef>> {
    let Some(id) = photo else {
        return Ok(None);
    };
    Ok(media::refs(db, &[id]).await?.remove(&id))
}

/// A site path or an `https` address without whitespace.
fn is_target(target: &str) -> bool {
    target.chars().count() <= TARGET_MAX
        && (is_site_path(target)
            || (https_url(target).is_some()
                && target
                    .chars()
                    .all(|c| !c.is_whitespace() && !c.is_control())))
}

/// The validated fields, or every error found.
fn validated(input: &HomeHeroUpdate) -> Result<(Option<Uuid>, Stored), ApiError> {
    let given = [
        ("photo_asset_id", input.photo_asset_id.is_some()),
        ("heading", input.heading.is_some()),
        ("lead", input.lead.is_some()),
        ("button_label", input.button_label.is_some()),
        ("button_target", input.button_target.is_some()),
    ];
    let missing: Vec<FieldError> = given
        .into_iter()
        .filter(|(_, given)| !given)
        .map(|(field, _)| invalid(field, "required"))
        .collect();
    if !missing.is_empty() {
        return Err(ApiError::Validation(missing));
    }

    let mut errors = Vec::new();
    let heading = clean(input.heading.clone().flatten().as_deref());
    let lead = clean(input.lead.clone().flatten().as_deref());
    let button_label = clean(input.button_label.clone().flatten().as_deref());
    let button_target = clean(input.button_target.clone().flatten().as_deref());
    for (field, value, max) in [
        ("heading", &heading, HEADING_MAX),
        ("lead", &lead, LEAD_MAX),
        ("button_label", &button_label, LABEL_MAX),
    ] {
        if value.as_ref().is_some_and(|v| v.chars().count() > max) {
            errors.push(invalid(field, "text_too_long"));
        }
    }
    if button_label.is_some() != button_target.is_some() {
        errors.push(invalid("button_label", "button_incomplete"));
    } else if button_target.as_deref().is_some_and(|t| !is_target(t)) {
        errors.push(invalid("button_target", "hero_target_invalid"));
    }
    if errors.is_empty() {
        Ok((
            input.photo_asset_id.flatten(),
            Stored {
                heading,
                lead,
                button_label,
                button_target,
            },
        ))
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// The Home Hero as the editor sees it.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn get(db: &PgPool) -> Result<HomeHero, ApiError> {
    let row = sqlx::query!(
        "SELECT hero_asset_id, hero_heading, hero_lead, hero_button_label,
                hero_button_target, hero_updated_at
         FROM village WHERE id = 1"
    )
    .fetch_optional(db)
    .await
    .context("reading the home hero")?
    .ok_or(ApiError::NotFound("village_not_initialized"))?;
    Ok(HomeHero {
        photo: photo_ref(db, row.hero_asset_id).await?,
        heading: row.hero_heading,
        lead: row.hero_lead,
        button_label: row.hero_button_label,
        button_target: row.hero_button_target,
        updated_at: row.hero_updated_at,
    })
}

/// Replace the Home Hero. One transaction holds the update, its Audit Entry
/// and the cache purge job; the job's id is returned with the hero. Values
/// equal to the stored ones change and record nothing.
///
/// # Errors
/// 422 `validation_failed` (`required`, `text_too_long`, `button_incomplete`,
/// `hero_target_invalid`) or `hero_not_ready` for a photo that is not a ready
/// image; 409 `stale_write` when `updated_at` is not the stored one; 404
/// `village_not_initialized`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    input: HomeHeroUpdate,
) -> Result<Outcome<HomeHero>, ApiError> {
    let (photo_asset_id, stored) = validated(&input)?;

    let mut tx = db.begin().await.context("starting transaction")?;
    writes::lock_village(&mut tx).await?;
    let before = sqlx::query!(
        "SELECT hero_asset_id, hero_heading, hero_lead, hero_button_label,
                hero_button_target, hero_updated_at
         FROM village WHERE id = 1"
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the home hero")?;

    // Stale before any domain rule: a newer edit is reported as such.
    if before.hero_updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    if let Some(photo) = photo_asset_id {
        ensure_image_ready(&mut tx, photo, "hero_not_ready").await?;
    }

    let changes = audit::diff(
        &Tracked {
            photo_asset_id: before.hero_asset_id,
            stored: Stored {
                heading: before.hero_heading,
                lead: before.hero_lead,
                button_label: before.hero_button_label,
                button_target: before.hero_button_target,
            },
        },
        &Tracked {
            photo_asset_id,
            stored: stored.clone(),
        },
    );
    if changes.is_empty() {
        let hero = HomeHero {
            photo: photo_ref(db, photo_asset_id).await?,
            heading: stored.heading,
            lead: stored.lead,
            button_label: stored.button_label,
            button_target: stored.button_target,
            updated_at: before.hero_updated_at,
        };
        return writes::unchanged(tx, hero).await;
    }

    let updated_at = sqlx::query_scalar!(
        "UPDATE village
         SET hero_asset_id = $1, hero_heading = $2, hero_lead = $3,
             hero_button_label = $4, hero_button_target = $5,
             hero_updated_at = clock_timestamp()
         WHERE id = 1
         RETURNING hero_updated_at",
        photo_asset_id,
        stored.heading,
        stored.lead,
        stored.button_label,
        stored.button_target,
    )
    .fetch_one(&mut *tx)
    .await
    .context("updating the home hero")?;

    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Home hero updated".to_owned(),
            changes,
            residents: &[],
        },
    )
    .await?;
    let purge_job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the home hero")?;

    let hero = HomeHero {
        photo: photo_ref(db, photo_asset_id).await?,
        heading: stored.heading,
        lead: stored.lead,
        button_label: stored.button_label,
        button_target: stored.button_target,
        updated_at,
    };
    Ok(Outcome::Changed {
        value: hero,
        purge_job: Some(purge_job),
    })
}
