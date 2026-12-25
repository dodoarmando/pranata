//! The Head's Welcome: a short text and a portrait on the home page, signed
//! by the village head's Tenure (D-24). The signature follows the Tenure: the
//! current head, else the latest one, else nobody.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{clean, ensure_image_ready};
use crate::government::{self, TenureKind, iso_date, iso_date_opt};
use crate::writes::{self, Outcome, invalid};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::UserId,
    media::{self, MediaRef},
};

const TEXT_MAX: usize = 3000;

/// Who signs the welcome: the village head's Tenure.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct WelcomeSigner {
    pub name: String,
    /// The Position's title, such as "Kepala Desa".
    pub title: String,
    pub kind: TenureKind,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
    /// Null while the Tenure is active.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub ends_on: Option<Date>,
}

/// Why the welcome needs an Administrator's attention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WelcomeWarning {
    /// The latest village head's Tenure has ended and nobody has taken over.
    HeadTenureEnded,
    /// No village head has ever been recorded.
    NoVillageHead,
}

/// The Head's Welcome as an Administrator edits it.
#[derive(Debug, Serialize, ToSchema)]
pub struct HeadsWelcome {
    /// Paragraphs separated by blank lines; `null` when empty.
    pub text: Option<String>,
    /// `null` when there is no portrait, or it is not processed yet.
    pub portrait: Option<MediaRef>,
    /// `null` when no village head has been recorded.
    pub signer: Option<WelcomeSigner>,
    pub warning: Option<WelcomeWarning>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Every field of the welcome. The nullable fields are required too: `null`
/// clears one, a missing key is a 422 (`required`).
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct HeadsWelcomeUpdate {
    /// Trimmed, at most 3000 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub text: Option<Option<String>>,
    /// A ready image asset, or `null` for no portrait.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<Uuid>, required = true)]
    pub portrait_asset_id: Option<Option<Uuid>>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The Head's Welcome on the public home page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicWelcome {
    /// The text split on blank lines.
    pub paragraphs: Vec<String>,
    pub portrait: Option<MediaRef>,
    /// The signer of an ended Tenure keeps their name and period (D-24).
    pub signer: Option<WelcomeSigner>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    text: Option<String>,
    portrait_asset_id: Option<Uuid>,
}

async fn signer(db: &PgPool) -> anyhow::Result<(Option<WelcomeSigner>, Option<WelcomeWarning>)> {
    let head = government::village_head(db).await?;
    let warning = match (&head.current, &head.last) {
        (Some(_), _) => None,
        (None, Some(_)) => Some(WelcomeWarning::HeadTenureEnded),
        (None, None) => Some(WelcomeWarning::NoVillageHead),
    };
    let signer = head.current.or(head.last).map(|tenure| WelcomeSigner {
        name: tenure.official.name,
        title: tenure.position.title,
        kind: tenure.kind,
        starts_on: tenure.starts_on,
        ends_on: tenure.ends_on,
    });
    Ok((signer, warning))
}

/// Why the welcome needs attention, if it does (the dashboard shows it).
///
/// # Errors
/// Fails when a query fails.
pub async fn warning(db: &PgPool) -> anyhow::Result<Option<WelcomeWarning>> {
    Ok(signer(db).await?.1)
}

async fn portrait_ref(db: &PgPool, portrait: Option<Uuid>) -> anyhow::Result<Option<MediaRef>> {
    let Some(id) = portrait else {
        return Ok(None);
    };
    Ok(media::refs(db, &[id]).await?.remove(&id))
}

/// The welcome as the editor sees it.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn get(db: &PgPool) -> Result<HeadsWelcome, ApiError> {
    let row = sqlx::query!(
        "SELECT welcome_text, welcome_portrait_asset_id, welcome_updated_at
         FROM village WHERE id = 1"
    )
    .fetch_optional(db)
    .await
    .context("reading the head's welcome")?
    .ok_or(ApiError::NotFound("village_not_initialized"))?;
    assemble(
        db,
        row.welcome_text,
        row.welcome_portrait_asset_id,
        row.welcome_updated_at,
    )
    .await
}

async fn assemble(
    db: &PgPool,
    text: Option<String>,
    portrait: Option<Uuid>,
    updated_at: OffsetDateTime,
) -> Result<HeadsWelcome, ApiError> {
    let (signer, warning) = signer(db).await?;
    Ok(HeadsWelcome {
        text,
        portrait: portrait_ref(db, portrait).await?,
        signer,
        warning,
        updated_at,
    })
}

/// The text with `\n` line ends, trimmed; `None` when blank.
fn normalised(text: Option<&str>) -> Option<String> {
    clean(text.map(|text| text.replace("\r\n", "\n")).as_deref())
}

/// The text split on blank lines, each paragraph keeping its own line breaks.
fn paragraphs(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        if line.trim().is_empty() {
            if !lines.is_empty() {
                found.push(lines.join("\n"));
                lines.clear();
            }
        } else {
            lines.push(line.trim_end());
        }
    }
    found
}

/// Replace the welcome. One transaction holds the update, its Audit Entry and
/// the cache purge job; the job's id is returned with the welcome. Values
/// equal to the stored ones change and record nothing.
///
/// # Errors
/// 422 `validation_failed` (`required`, `text_too_long`) or `photo_not_ready`
/// for a portrait that is not a ready image; 409 `stale_write`; 404
/// `village_not_initialized`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    input: HeadsWelcomeUpdate,
) -> Result<Outcome<HeadsWelcome>, ApiError> {
    let missing: Vec<FieldError> = [
        ("text", input.text.is_some()),
        ("portrait_asset_id", input.portrait_asset_id.is_some()),
    ]
    .into_iter()
    .filter(|(_, given)| !given)
    .map(|(field, _)| invalid(field, "required"))
    .collect();
    if !missing.is_empty() {
        return Err(ApiError::Validation(missing));
    }
    let text = normalised(input.text.flatten().as_deref());
    if text.as_ref().is_some_and(|t| t.chars().count() > TEXT_MAX) {
        return Err(ApiError::Validation(vec![invalid("text", "text_too_long")]));
    }
    let portrait = input.portrait_asset_id.flatten();

    let mut tx = db.begin().await.context("starting transaction")?;
    writes::lock_village(&mut tx).await?;
    let before = sqlx::query!(
        "SELECT welcome_text, welcome_portrait_asset_id, welcome_updated_at
         FROM village WHERE id = 1"
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the head's welcome")?;

    // Stale before any domain rule: a newer edit is reported as such.
    if before.welcome_updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    if let Some(portrait) = portrait {
        ensure_image_ready(&mut tx, portrait, "photo_not_ready").await?;
    }

    let changes = audit::diff(
        &Tracked {
            text: before.welcome_text,
            portrait_asset_id: before.welcome_portrait_asset_id,
        },
        &Tracked {
            text: text.clone(),
            portrait_asset_id: portrait,
        },
    );
    if changes.is_empty() {
        let value = assemble(db, text, portrait, before.welcome_updated_at).await?;
        return writes::unchanged(tx, value).await;
    }

    let updated_at = sqlx::query_scalar!(
        "UPDATE village
         SET welcome_text = $1, welcome_portrait_asset_id = $2,
             welcome_updated_at = clock_timestamp()
         WHERE id = 1
         RETURNING welcome_updated_at",
        text,
        portrait,
    )
    .fetch_one(&mut *tx)
    .await
    .context("updating the head's welcome")?;

    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Head's welcome updated".to_owned(),
            changes,
            residents: &[],
        },
    )
    .await?;
    let purge_job = writes::enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the head's welcome")?;

    let value = assemble(db, text, portrait, updated_at).await?;
    Ok(Outcome::Changed {
        value,
        purge_job: Some(purge_job),
    })
}

/// The welcome of the public home page.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists, 404
/// `welcome_empty` when there is no text.
pub async fn public(db: &PgPool) -> Result<PublicWelcome, ApiError> {
    writes::ensure_village(db).await?;
    let row =
        sqlx::query!("SELECT welcome_text, welcome_portrait_asset_id FROM village WHERE id = 1")
            .fetch_one(db)
            .await
            .context("reading the head's welcome")?;
    let paragraphs = row
        .welcome_text
        .as_deref()
        .map(paragraphs)
        .filter(|found| !found.is_empty())
        .ok_or(ApiError::NotFound("welcome_empty"))?;
    let (signer, _) = signer(db).await?;
    Ok(PublicWelcome {
        paragraphs,
        portrait: portrait_ref(db, row.welcome_portrait_asset_id).await?,
        signer,
    })
}
