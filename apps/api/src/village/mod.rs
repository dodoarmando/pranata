//! The Installation's single Village: identity taken from the bundled region
//! dataset (D-02).

pub mod boundary;
pub mod colour;
pub mod landmarks;
pub mod map;
pub mod profile;
pub mod region;
pub mod settings;
pub mod setup;

use std::collections::{HashMap, HashSet};

use anyhow::Context;
use serde::Serialize;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::audit::{self, AuditAction, NewAuditEntry};
use crate::ids::UserId;
use crate::media::{self, MediaRef};
use crate::region_codes::{self, TimeZone, VillageCode};
use crate::rich_text;
use crate::website::hero::{PublicHomeHero, Stored as HeroText};
use profile::RpjmdesPeriod;
use settings::PublicVillageSettings;

/// What the public site shows about the Village.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct VillageProfile {
    /// Dotted 10-digit village code.
    pub code: String,
    pub name: String,
    pub district: String,
    pub regency: String,
    pub province: String,
    /// IANA time zone name.
    pub time_zone: String,
    /// The overview as sanitized HTML; `null` until an Administrator writes
    /// one.
    pub overview_html: Option<String>,
    /// Hero photo; `null` until an Administrator picks one. The same photo
    /// as `home_hero.photo`, kept for the home page of release 0.3.0.
    pub hero: Option<MediaRef>,
    /// The text and photo at the top of the home page.
    pub home_hero: PublicHomeHero,
    /// `null` until an Administrator writes one.
    pub vision: Option<String>,
    /// In the order the Village lists them.
    pub missions: Vec<String>,
    /// The medium-term plan (`RPJMDes`) years; `null` until set.
    pub rpjmdes: Option<RpjmdesPeriod>,
    /// The Village's own choices: logo, colour, contacts and the rest.
    pub settings: PublicVillageSettings,
}

/// Why `init` failed.
#[derive(Debug, thiserror::Error)]
pub enum InitError {
    #[error("the village code is not in the bundled region dataset")]
    UnknownCode,
    #[error("a village is already initialised")]
    AlreadyInitialised,
    #[error(transparent)]
    Internal(#[from] anyhow::Error),
}

/// The choices the Setup Wizard asks for besides the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupChoices {
    /// What this Village calls its sub-village areas ("Dusun", "Banjar").
    pub hamlet_term: String,
    /// Whether the Village's areas have an RW level above RT.
    pub region_has_rw: bool,
}

impl Default for SetupChoices {
    fn default() -> Self {
        Self {
            hamlet_term: "Dusun".to_owned(),
            region_has_rw: true,
        }
    }
}

/// Create the single Village from its code, with an audit entry in the same
/// transaction.
///
/// # Errors
/// `UnknownCode` when the dataset has no such village, `AlreadyInitialised`
/// when the row exists, `Internal` on database failures.
pub async fn init(
    pool: &PgPool,
    code: &VillageCode,
    choices: &SetupChoices,
    actor: Option<UserId>,
) -> Result<VillageProfile, InitError> {
    let mut tx = pool.begin().await.context("starting transaction")?;
    let profile = insert(&mut tx, code, choices, actor).await?;
    tx.commit().await.context("committing village init")?;
    Ok(profile)
}

/// `init` inside the caller's transaction, so the Setup Wizard can add its
/// purge job to the same commit.
pub(crate) async fn insert(
    conn: &mut PgConnection,
    code: &VillageCode,
    choices: &SetupChoices,
    actor: Option<UserId>,
) -> Result<VillageProfile, InitError> {
    let record = region_codes::lookup(code).ok_or(InitError::UnknownCode)?;
    let inserted = sqlx::query_scalar!(
        r#"INSERT INTO village
               (id, code, name, district, regency, province, time_zone, hamlet_term, region_has_rw)
           VALUES (1, $1, $2, $3, $4, $5, $6, $7, $8)
           ON CONFLICT (id) DO NOTHING
           RETURNING id"#,
        code.as_str(),
        record.village,
        record.district,
        record.regency,
        record.province,
        record.time_zone.iana_name(),
        choices.hamlet_term,
        choices.region_has_rw,
    )
    .fetch_optional(&mut *conn)
    .await
    .context("inserting village")?;
    if inserted.is_none() {
        return Err(InitError::AlreadyInitialised);
    }
    audit::record(
        conn,
        NewAuditEntry {
            actor,
            action: AuditAction::Create,
            object_type: "village",
            object_id: code.to_string(),
            summary: format!("Village initialised from code {code}"),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    Ok(profile_from(
        Identity {
            code: code.to_string(),
            name: record.village,
            district: record.district,
            regency: record.regency,
            province: record.province,
            time_zone: record.time_zone.iana_name().to_owned(),
        },
        None,
        None,
        PublicHomeHero::default(),
        Statements::default(),
        PublicVillageSettings::initial(choices),
    ))
}

/// Whether the Village still has to be created (no `village` row yet).
///
/// # Errors
/// Fails when the query fails.
pub async fn setup_required(conn: &mut PgConnection) -> anyhow::Result<bool> {
    let exists = sqlx::query_scalar!(r#"SELECT EXISTS (SELECT 1 FROM village) AS "exists!""#)
        .fetch_one(conn)
        .await
        .context("checking whether the village exists")?;
    Ok(!exists)
}

/// The vision, missions and `RPJMDes` period columns of the `village` row.
#[derive(Default)]
struct Statements {
    vision: Option<String>,
    missions: Vec<String>,
    rpjmdes: Option<RpjmdesPeriod>,
}

/// The identity columns of the `village` row.
struct Identity {
    code: String,
    name: String,
    district: String,
    regency: String,
    province: String,
    time_zone: String,
}

/// The one place a `VillageProfile` is assembled, so `init` and `get` cannot
/// drift apart.
fn profile_from(
    identity: Identity,
    overview_html: Option<String>,
    hero: Option<MediaRef>,
    home_hero: PublicHomeHero,
    statements: Statements,
    settings: PublicVillageSettings,
) -> VillageProfile {
    VillageProfile {
        code: identity.code,
        name: identity.name,
        district: identity.district,
        regency: identity.regency,
        province: identity.province,
        time_zone: identity.time_zone,
        overview_html,
        hero,
        home_hero,
        vision: statements.vision,
        missions: statements.missions,
        rpjmdes: statements.rpjmdes,
        settings,
    }
}

/// Load every image the profile shows (the hero and the ones in `overview`)
/// with a single query.
async fn load_images(
    pool: &PgPool,
    overview: Option<&Value>,
    hero: Option<Uuid>,
) -> anyhow::Result<HashMap<Uuid, MediaRef>> {
    let mut ids = HashSet::new();
    ids.extend(hero);
    if let Some(overview) = overview {
        rich_text::image_ids(overview, &mut ids);
    }
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<Uuid> = ids.into_iter().collect();
    media::refs(pool, &ids).await
}

/// The Village profile, or `None` before `init`.
///
/// # Errors
/// Fails when the query fails or the stored time zone is unknown.
pub async fn get(pool: &PgPool) -> anyhow::Result<Option<VillageProfile>> {
    let row = sqlx::query!(
        "SELECT code, name, district, regency, province, time_zone, overview, hero_asset_id,
                vision, missions, rpjmdes_start, rpjmdes_end, hero_heading, hero_lead,
                hero_button_label, hero_button_target
         FROM village WHERE id = 1"
    )
    .fetch_optional(pool)
    .await
    .context("reading village")?;
    let Some(row) = row else {
        return Ok(None);
    };
    let settings = settings::public(pool)
        .await?
        .context("the village row vanished while reading it")?;
    let zone = TimeZone::from_iana_name(&row.time_zone)
        .with_context(|| format!("unknown stored time zone {}", row.time_zone))?;
    let images = load_images(pool, row.overview.as_ref(), row.hero_asset_id).await?;
    // Stored documents were sanitized on write; validating again is cheap
    // and keeps `to_html` fed with a `RichTextDoc` only.
    let overview_html = row
        .overview
        .as_ref()
        .map(|value| {
            let doc = rich_text::validate(value).context("stored overview is invalid")?;
            Ok::<_, anyhow::Error>(rich_text::to_html(&doc, &|id| images.get(&id).cloned()))
        })
        .transpose()?;
    let hero = row.hero_asset_id.and_then(|id| images.get(&id).cloned());
    let home_hero = PublicHomeHero::from_columns(
        hero.clone(),
        HeroText {
            heading: row.hero_heading,
            lead: row.hero_lead,
            button_label: row.hero_button_label,
            button_target: row.hero_button_target,
        },
    );
    Ok(Some(profile_from(
        Identity {
            code: row.code,
            name: row.name,
            district: row.district,
            regency: row.regency,
            province: row.province,
            time_zone: zone.iana_name().to_owned(),
        },
        overview_html,
        hero,
        home_hero,
        Statements {
            vision: row.vision,
            missions: profile::missions_from_column(row.missions)?,
            rpjmdes: RpjmdesPeriod::from_columns(row.rpjmdes_start, row.rpjmdes_end),
        },
        settings,
    )))
}

/// The Village's time zone, WIB before `init`.
///
/// # Errors
/// Fails when the query fails or the stored time zone is unknown.
pub async fn time_zone(pool: &PgPool) -> anyhow::Result<TimeZone> {
    let name = sqlx::query_scalar!("SELECT time_zone FROM village WHERE id = 1")
        .fetch_optional(pool)
        .await
        .context("reading village time zone")?;
    match name {
        None => Ok(TimeZone::Wib),
        Some(name) => TimeZone::from_iana_name(&name)
            .with_context(|| format!("unknown stored time zone {name}")),
    }
}
