//! The Village's own choices: logo, colour, Hamlet term, office contacts and
//! hours, social links, tile source and the external service URL (D-02, D-12,
//! D-35).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool, types::time::OffsetDateTime as DbTime};
use time::OffsetDateTime;
use url::Url;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{colour, setup};
use crate::writes::{self, Outcome, invalid};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::UserId,
    media::{self, MediaRef},
};

/// Minimum contrast of white text on the primary colour (WCAG AA).
const MIN_CONTRAST: f64 = 4.5;
const ADDRESS_MAX: usize = 300;
const EMAIL_MAX: usize = 254;
const SERVICE_URL_MAX: usize = 500;

/// Where the office can be reached. Every part is optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct OfficeContact {
    pub address: Option<String>,
    /// Five digits.
    pub postal_code: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub whatsapp: Option<String>,
}

/// One day's opening interval. A day that is not listed is closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct OfficeHours {
    /// ISO weekday: 1 is Monday, 7 is Sunday.
    pub day: u8,
    /// `HH:MM`.
    pub opens: String,
    /// `HH:MM`, later than `opens`.
    pub closes: String,
}

/// A social network the Village can link to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SocialKind {
    Facebook,
    Instagram,
    Youtube,
    Tiktok,
    X,
}

impl SocialKind {
    /// Hosts that belong to the network, without `www.` or `m.`.
    fn hosts(self) -> &'static [&'static str] {
        match self {
            Self::Facebook => &["facebook.com", "fb.com"],
            Self::Instagram => &["instagram.com"],
            Self::Youtube => &["youtube.com", "youtu.be"],
            Self::Tiktok => &["tiktok.com"],
            Self::X => &["x.com", "twitter.com"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct SocialLink {
    pub kind: SocialKind,
    /// An `https` address on the network's own host.
    pub url: String,
}

/// Where the public map takes its tiles from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TileSource {
    Openstreetmap,
    EsriWorldImagery,
}

impl TileSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Openstreetmap => "openstreetmap",
            Self::EsriWorldImagery => "esri_world_imagery",
        }
    }

    /// The tile source a row stores.
    ///
    /// # Errors
    /// Fails when the stored value is not a known source.
    pub fn from_db(value: &str) -> anyhow::Result<Self> {
        match value {
            "openstreetmap" => Ok(Self::Openstreetmap),
            "esri_world_imagery" => Ok(Self::EsriWorldImagery),
            other => anyhow::bail!("unknown stored tile source {other}"),
        }
    }
}

/// The settings the public site reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct PublicVillageSettings {
    /// What this Village calls its sub-village areas.
    pub hamlet_term: String,
    /// Whether the areas have an RW level above RT.
    pub region_has_rw: bool,
    pub logo: Option<MediaRef>,
    /// `#rrggbb` in lower case; `null` means the product colour `#006d4b`.
    pub primary_colour: Option<String>,
    pub office: OfficeContact,
    /// Ordered by day.
    pub office_hours: Vec<OfficeHours>,
    /// Ordered as the networks are listed in `SocialKind`.
    pub social_links: Vec<SocialLink>,
    pub tile_source: TileSource,
    pub service_url: Option<String>,
}

impl PublicVillageSettings {
    /// The settings of a Village that has just been created.
    pub(crate) fn initial(choices: &super::SetupChoices) -> Self {
        Self {
            hamlet_term: choices.hamlet_term.clone(),
            region_has_rw: choices.region_has_rw,
            logo: None,
            primary_colour: None,
            office: OfficeContact::default(),
            office_hours: Vec::new(),
            social_links: Vec::new(),
            tile_source: TileSource::Openstreetmap,
            service_url: None,
        }
    }
}

/// What an Administrator edits.
#[derive(Debug, Serialize, ToSchema)]
pub struct VillageSettings {
    #[serde(flatten)]
    pub settings: PublicVillageSettings,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The edit an Administrator submits.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VillageSettingsUpdate {
    /// 1 to 20 characters.
    pub hamlet_term: String,
    pub region_has_rw: bool,
    /// A ready image asset, or `null` for no logo.
    pub logo_asset_id: Option<Uuid>,
    /// `#rrggbb`; dark enough for white text (contrast 4.5 or more).
    pub primary_colour: Option<String>,
    pub office: OfficeContact,
    /// One interval per day, `opens` before `closes`.
    pub office_hours: Vec<OfficeHours>,
    /// At most one link per network, on that network's host.
    pub social_links: Vec<SocialLink>,
    pub tile_source: TileSource,
    /// An `https` address of at most 500 characters.
    pub service_url: Option<String>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The stored fields, which the Audit Entry diffs.
#[derive(Debug, Clone, Serialize)]
struct Stored {
    hamlet_term: String,
    region_has_rw: bool,
    logo_asset_id: Option<Uuid>,
    primary_colour: Option<String>,
    office_address: Option<String>,
    office_postal_code: Option<String>,
    office_phone: Option<String>,
    office_email: Option<String>,
    office_whatsapp: Option<String>,
    office_hours: Vec<OfficeHours>,
    social_links: Vec<SocialLink>,
    tile_source: TileSource,
    service_url: Option<String>,
}

impl Stored {
    fn into_public(self, logo: Option<MediaRef>) -> PublicVillageSettings {
        PublicVillageSettings {
            hamlet_term: self.hamlet_term,
            region_has_rw: self.region_has_rw,
            logo,
            primary_colour: self.primary_colour,
            office: OfficeContact {
                address: self.office_address,
                postal_code: self.office_postal_code,
                phone: self.office_phone,
                email: self.office_email,
                whatsapp: self.office_whatsapp,
            },
            office_hours: self.office_hours,
            social_links: self.social_links,
            tile_source: self.tile_source,
            service_url: self.service_url,
        }
    }
}

/// The columns, as the database returns them.
struct Row {
    hamlet_term: String,
    region_has_rw: bool,
    logo_asset_id: Option<Uuid>,
    primary_colour: Option<String>,
    office_address: Option<String>,
    office_postal_code: Option<String>,
    office_phone: Option<String>,
    office_email: Option<String>,
    office_whatsapp: Option<String>,
    office_hours: Value,
    social_links: Value,
    tile_source: String,
    service_url: Option<String>,
    settings_updated_at: DbTime,
}

impl Row {
    fn stored(self) -> anyhow::Result<(Stored, DbTime)> {
        let stored = Stored {
            hamlet_term: self.hamlet_term,
            region_has_rw: self.region_has_rw,
            logo_asset_id: self.logo_asset_id,
            primary_colour: self.primary_colour,
            office_address: self.office_address,
            office_postal_code: self.office_postal_code,
            office_phone: self.office_phone,
            office_email: self.office_email,
            office_whatsapp: self.office_whatsapp,
            office_hours: serde_json::from_value(self.office_hours)
                .context("stored office hours are invalid")?,
            social_links: serde_json::from_value(self.social_links)
                .context("stored social links are invalid")?,
            tile_source: TileSource::from_db(&self.tile_source)?,
            service_url: self.service_url,
        };
        Ok((stored, self.settings_updated_at))
    }
}

async fn logo_ref(db: &PgPool, logo: Option<Uuid>) -> anyhow::Result<Option<MediaRef>> {
    let Some(id) = logo else {
        return Ok(None);
    };
    Ok(media::refs(db, &[id]).await?.remove(&id))
}

async fn read(db: &PgPool) -> anyhow::Result<Option<(Stored, DbTime)>> {
    let row = sqlx::query_as!(
        Row,
        "SELECT hamlet_term, region_has_rw, logo_asset_id, primary_colour,
                office_address, office_postal_code, office_phone, office_email,
                office_whatsapp, office_hours, social_links, tile_source,
                service_url, settings_updated_at
         FROM village WHERE id = 1"
    )
    .fetch_optional(db)
    .await
    .context("reading the village settings")?;
    row.map(Row::stored).transpose()
}

/// The settings as the editor sees them.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn get(db: &PgPool) -> Result<VillageSettings, ApiError> {
    let (stored, updated_at) = read(db)
        .await?
        .ok_or(ApiError::NotFound("village_not_initialized"))?;
    let logo = logo_ref(db, stored.logo_asset_id).await?;
    Ok(VillageSettings {
        settings: stored.into_public(logo),
        updated_at,
    })
}

/// The settings the public site shows, or `None` before the Village exists.
pub(crate) async fn public(db: &PgPool) -> anyhow::Result<Option<PublicVillageSettings>> {
    let Some((stored, _)) = read(db).await? else {
        return Ok(None);
    };
    let logo = logo_ref(db, stored.logo_asset_id).await?;
    Ok(Some(stored.into_public(logo)))
}

/// Trimmed text, `None` when nothing is left.
fn text(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn valid_postal_code(value: &str) -> bool {
    value.len() == 5 && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_phone(value: &str) -> bool {
    (6..=20).contains(&value.chars().count())
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '+' | '-' | '(' | ')'))
}

fn valid_email(value: &str) -> bool {
    value.chars().count() <= EMAIL_MAX
        && !value.chars().any(char::is_whitespace)
        && value.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty() && !domain.is_empty() && !domain.contains('@')
        })
}

/// Minutes since midnight of an `HH:MM` time.
fn minutes(value: &str) -> Option<u16> {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let digit = |i: usize| {
        bytes[i]
            .is_ascii_digit()
            .then(|| u16::from(bytes[i] - b'0'))
    };
    let hour = digit(0)? * 10 + digit(1)?;
    let minute = digit(3)? * 10 + digit(4)?;
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

fn valid_hours(hours: &[OfficeHours]) -> bool {
    let mut days = std::collections::HashSet::new();
    hours.iter().all(|entry| {
        (1..=7).contains(&entry.day)
            && days.insert(entry.day)
            && matches!(
                (minutes(&entry.opens), minutes(&entry.closes)),
                (Some(opens), Some(closes)) if opens < closes
            )
    })
}

pub(crate) fn https_url(value: &str) -> Option<Url> {
    Url::parse(value)
        .ok()
        .filter(|url| url.scheme() == "https" && url.host_str().is_some())
}

fn valid_social_link(link: &SocialLink) -> bool {
    https_url(&link.url).is_some_and(|url| {
        let host = url.host_str().unwrap_or_default();
        let host = host
            .strip_prefix("www.")
            .or_else(|| host.strip_prefix("m."))
            .unwrap_or(host);
        link.kind.hosts().contains(&host)
    })
}

fn valid_social_links(links: &[SocialLink]) -> bool {
    let mut kinds = std::collections::HashSet::new();
    links
        .iter()
        .all(|link| kinds.insert(link.kind) && valid_social_link(link))
}

/// Check every field and normalise it, reporting all errors together.
fn validate(input: &VillageSettingsUpdate) -> Result<Stored, Vec<FieldError>> {
    let mut errors = Vec::new();
    let hamlet_term = setup::hamlet_term(&input.hamlet_term)
        .map_err(|error| errors.push(error))
        .unwrap_or_default();

    let primary_colour = text(input.primary_colour.as_deref()).map(|value| value.to_lowercase());
    if let Some(value) = &primary_colour {
        if !colour::is_hex(value) {
            errors.push(invalid("primary_colour", "colour_invalid"));
        } else if colour::contrast_with_white(value) < MIN_CONTRAST {
            errors.push(invalid("primary_colour", "colour_contrast"));
        }
    }

    let office = &input.office;
    let address = text(office.address.as_deref());
    if address
        .as_ref()
        .is_some_and(|value| value.chars().count() > ADDRESS_MAX)
    {
        errors.push(invalid("office.address", "text_too_long"));
    }
    let postal_code = text(office.postal_code.as_deref());
    if postal_code
        .as_deref()
        .is_some_and(|v| !valid_postal_code(v))
    {
        errors.push(invalid("office.postal_code", "postal_code_invalid"));
    }
    let phone = text(office.phone.as_deref());
    if phone.as_deref().is_some_and(|v| !valid_phone(v)) {
        errors.push(invalid("office.phone", "phone_invalid"));
    }
    let email = text(office.email.as_deref());
    if email.as_deref().is_some_and(|v| !valid_email(v)) {
        errors.push(invalid("office.email", "email_invalid"));
    }
    let whatsapp = text(office.whatsapp.as_deref());
    if whatsapp.as_deref().is_some_and(|v| !valid_phone(v)) {
        errors.push(invalid("office.whatsapp", "phone_invalid"));
    }

    if !valid_hours(&input.office_hours) {
        errors.push(invalid("office_hours", "hours_invalid"));
    }
    if !valid_social_links(&input.social_links) {
        errors.push(invalid("social_links", "social_url_invalid"));
    }
    let service_url = text(input.service_url.as_deref());
    if service_url
        .as_deref()
        .is_some_and(|v| v.chars().count() > SERVICE_URL_MAX || https_url(v).is_none())
    {
        errors.push(invalid("service_url", "url_invalid"));
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let mut office_hours = input.office_hours.clone();
    office_hours.sort_by_key(|entry| entry.day);
    let mut social_links = input.social_links.clone();
    social_links.sort_by_key(|link| link.kind);
    Ok(Stored {
        hamlet_term,
        region_has_rw: input.region_has_rw,
        logo_asset_id: input.logo_asset_id,
        primary_colour,
        office_address: address,
        office_postal_code: postal_code,
        office_phone: phone,
        office_email: email,
        office_whatsapp: whatsapp,
        office_hours,
        social_links,
        tile_source: input.tile_source,
        service_url,
    })
}

/// The RW level may change only while no RW or RT exists, active or not.
async fn ensure_no_region_levels(conn: &mut sqlx::PgConnection) -> Result<(), ApiError> {
    let in_use = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM region_units WHERE level IN ('rw', 'rt')
           ) AS "in_use!""#
    )
    .fetch_one(conn)
    .await
    .context("checking the region levels")?;
    if in_use {
        return Err(ApiError::Conflict("region_levels_in_use"));
    }
    Ok(())
}

/// The logo must be an image that finished processing.
pub(crate) async fn ensure_logo_ready(conn: &mut PgConnection, id: Uuid) -> Result<(), ApiError> {
    let ready = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM media_assets
               WHERE id = $1 AND kind = 'image' AND status = 'ready'
           ) AS "ready!""#,
        id
    )
    .fetch_one(conn)
    .await
    .context("checking the logo asset")?;
    if ready {
        Ok(())
    } else {
        Err(ApiError::Unprocessable("logo_not_ready"))
    }
}

/// Replace the settings. One transaction holds the update, its Audit Entry
/// and the cache purge job; the job's id is returned with the settings.
///
/// # Errors
/// 422 `validation_failed` with every field error, or `logo_not_ready` when
/// the logo is not a ready image; 409 `stale_write` when `updated_at` is not
/// the stored one, or `region_levels_in_use` when `region_has_rw` changes while
/// an RW or RT exists; 404 `village_not_initialized`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    input: VillageSettingsUpdate,
) -> Result<Outcome<VillageSettings>, ApiError> {
    let after = validate(&input).map_err(ApiError::Validation)?;
    let hours = serde_json::to_value(&after.office_hours).context("encoding office hours")?;
    let links = serde_json::to_value(&after.social_links).context("encoding social links")?;

    let mut tx = db.begin().await.context("starting transaction")?;
    // Lock the row so the audited "before" is the state this update replaces.
    let (before, stored_at) = sqlx::query_as!(
        Row,
        "SELECT hamlet_term, region_has_rw, logo_asset_id, primary_colour,
                office_address, office_postal_code, office_phone, office_email,
                office_whatsapp, office_hours, social_links, tile_source,
                service_url, settings_updated_at
         FROM village WHERE id = 1 FOR UPDATE"
    )
    .fetch_optional(&mut *tx)
    .await
    .context("reading the village settings")?
    .ok_or(ApiError::NotFound("village_not_initialized"))?
    .stored()?;
    // Stale before any domain rule: a newer edit is reported as such.
    if stored_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }

    if before.region_has_rw != after.region_has_rw {
        ensure_no_region_levels(&mut tx).await?;
    }

    if let Some(logo) = after.logo_asset_id {
        ensure_logo_ready(&mut tx, logo).await?;
    }

    let changes = audit::diff(&before, &after);
    if changes.is_empty() {
        // Nothing was written; end the transaction to release the row lock.
        tx.commit()
            .await
            .context("ending the settings transaction")?;
        let logo = logo_ref(db, after.logo_asset_id).await?;
        return Ok(Outcome::Unchanged(VillageSettings {
            settings: after.into_public(logo),
            updated_at: stored_at,
        }));
    }

    let updated_at = sqlx::query_scalar!(
        "UPDATE village
         SET hamlet_term = $1, region_has_rw = $2, logo_asset_id = $3,
             primary_colour = $4, office_address = $5, office_postal_code = $6,
             office_phone = $7, office_email = $8, office_whatsapp = $9,
             office_hours = $10, social_links = $11, tile_source = $12,
             service_url = $13, settings_updated_at = clock_timestamp()
         WHERE id = 1 AND settings_updated_at = $14
         RETURNING settings_updated_at",
        after.hamlet_term,
        after.region_has_rw,
        after.logo_asset_id,
        after.primary_colour,
        after.office_address,
        after.office_postal_code,
        after.office_phone,
        after.office_email,
        after.office_whatsapp,
        hours,
        links,
        after.tile_source.as_str(),
        after.service_url,
        input.updated_at,
    )
    .fetch_optional(&mut *tx)
    .await
    .context("updating the village settings")?
    .ok_or(ApiError::Conflict("stale_write"))?;

    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Village settings updated".to_owned(),
            changes,
            residents: &[],
        },
    )
    .await?;
    let purge_job = writes::enqueue_purge(&mut tx).await?;
    tx.commit()
        .await
        .context("committing the settings update")?;

    let logo = logo_ref(db, after.logo_asset_id).await?;
    Ok(Outcome::Changed {
        value: VillageSettings {
            settings: after.into_public(logo),
            updated_at,
        },
        purge_job: Some(purge_job),
    })
}
