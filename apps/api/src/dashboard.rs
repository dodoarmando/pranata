//! The admin dashboard: what needs attention, one section per Permission
//! (D-23, D-24). A section the User may not see is `None`, never empty.

use anyhow::Context;
use serde::Serialize;
use sqlx::PgPool;
use time::{Date, Duration};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState,
    access::Permission,
    audit::{self, AuditFilter, AuditReader, AuditRow},
    auth::CurrentUser,
    content::{ContentKind, announcements},
    government::{self, iso_date},
    ids::ContentId,
    media::{self, MediaRef},
    population::{
        access::Showing,
        months,
        progress::{self, Progress},
        state,
    },
    region_codes::TimeZone,
    village,
    website::welcome::{self, WelcomeWarning},
};

/// Announcements ending within this many days are listed.
const ENDING_DAYS: i64 = 7;
/// Entries in "recent changes".
const RECENT: i64 = 5;

/// The Village card.
#[derive(Debug, Serialize, ToSchema)]
pub struct VillageCard {
    pub name: String,
    pub code: String,
    pub district: String,
    pub regency: String,
    pub province: String,
    /// The village head now; `null` while nobody holds the Position.
    pub head_name: Option<String>,
    /// How the Village calls a Hamlet, such as "Dusun".
    pub hamlet_term: String,
    /// The logo, when one is uploaded and ready.
    pub logo: Option<MediaRef>,
}

/// Submitted items of one kind.
#[derive(Debug, Serialize, ToSchema)]
pub struct KindCount {
    pub kind: ContentKind,
    pub count: i64,
}

/// Submitted items waiting for a publisher.
#[derive(Debug, Serialize, ToSchema)]
pub struct PendingContent {
    pub total: i64,
    /// Only kinds with at least one item.
    pub by_kind: Vec<KindCount>,
}

/// The signed-in User's own items.
#[derive(Debug, Serialize, ToSchema)]
pub struct MyContent {
    pub draft: i64,
    pub submitted: i64,
}

/// What is missing from the Village's data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum IncompleteCode {
    LogoMissing,
    MissionsMissing,
    /// An active Hamlet has no head Position, or its Position has no active
    /// Tenure; `hamlet` names it.
    HamletHeadMissing,
    VillageHeadMissing,
    OfficeLocationMissing,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct IncompleteItem {
    pub code: IncompleteCode,
    /// The Hamlet's name, for `hamlet_head_missing`.
    pub hamlet: Option<String>,
}

/// A Published Announcement that ends soon.
#[derive(Debug, Serialize, ToSchema)]
pub struct EndingAnnouncement {
    pub id: ContentId,
    pub title: String,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub ends_on: Date,
    /// 0 on the last day.
    pub days_left: i64,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ActiveUsers {
    pub active: i64,
    pub total: i64,
}

/// What waits after the lock (D-84).
#[derive(Debug, Serialize, ToSchema)]
pub struct Waiting {
    /// Every month that is over in the Village and not Sent, closed or not, by
    /// its first day, the earliest first.
    #[serde(serialize_with = "iso_dates")]
    #[schema(value_type = Vec<String>)]
    pub months: Vec<Date>,
    /// Residents, counted as the progress before the lock counts them.
    pub without_nik: i64,
    /// Families.
    pub without_card_number: i64,
}

fn iso_dates<S: serde::Serializer>(dates: &[Date], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_seq(dates.iter().map(ToString::to_string))
}

/// The dashboard; each section is present only with its Permission.
#[derive(Debug, Serialize, ToSchema)]
pub struct Dashboard {
    pub village: Option<VillageCard>,
    pub pending_content: Option<PendingContent>,
    pub my_content: Option<MyContent>,
    pub incomplete_village: Option<Vec<IncompleteItem>>,
    pub ending_announcements: Option<Vec<EndingAnnouncement>>,
    pub welcome_warning: Option<WelcomeWarning>,
    pub recent_changes: Option<Vec<AuditRow>>,
    pub active_users: Option<ActiveUsers>,
    /// How far each RT is (D-84): for `resident.write`, while population data
    /// is on and the Baseline is not locked.
    pub population: Option<Progress>,
    /// What waits (D-84): for `resident.write`, while population data is on and
    /// the Baseline is locked.
    pub population_waiting: Option<Waiting>,
}

fn has(user: &CurrentUser, permission: Permission) -> bool {
    user.permissions.contains(&permission)
}

async fn village_card(db: &PgPool) -> anyhow::Result<Option<VillageCard>> {
    let row = sqlx::query!(
        "SELECT name, code, district, regency, province, hamlet_term, logo_asset_id
         FROM village WHERE id = 1"
    )
    .fetch_optional(db)
    .await
    .context("reading the village card")?;
    let Some(row) = row else {
        return Ok(None);
    };
    let head = government::village_head(db).await?;
    let logo = match row.logo_asset_id {
        Some(id) => media::refs(db, &[id]).await?.remove(&id),
        None => None,
    };
    Ok(Some(VillageCard {
        name: row.name,
        code: row.code,
        district: row.district,
        regency: row.regency,
        province: row.province,
        head_name: head.current.map(|tenure| tenure.official.name),
        hamlet_term: row.hamlet_term,
        logo,
    }))
}

async fn pending_content(db: &PgPool) -> anyhow::Result<PendingContent> {
    let rows = sqlx::query!(
        r#"SELECT kind, count(*) AS "count!" FROM content_items
           WHERE status = 'submitted' GROUP BY kind ORDER BY kind"#
    )
    .fetch_all(db)
    .await
    .context("counting submitted items")?;
    let mut by_kind = Vec::new();
    for row in rows {
        by_kind.push(KindCount {
            kind: ContentKind::parse(&row.kind)
                .with_context(|| format!("unknown stored content kind {}", row.kind))?,
            count: row.count,
        });
    }
    Ok(PendingContent {
        total: by_kind.iter().map(|entry| entry.count).sum(),
        by_kind,
    })
}

async fn my_content(db: &PgPool, user: &CurrentUser) -> anyhow::Result<MyContent> {
    let row = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE status = 'draft') AS "draft!",
                  count(*) FILTER (WHERE status = 'submitted') AS "submitted!"
           FROM content_items WHERE author_id = $1"#,
        user.id.0
    )
    .fetch_one(db)
    .await
    .context("counting the User's items")?;
    Ok(MyContent {
        draft: row.draft,
        submitted: row.submitted,
    })
}

async fn incomplete_village(db: &PgPool) -> anyhow::Result<Vec<IncompleteItem>> {
    let mut items = Vec::new();
    let village = sqlx::query!(
        r#"SELECT logo_asset_id IS NULL AS "no_logo!",
                  jsonb_array_length(missions) = 0 AS "no_missions!",
                  (office_latitude IS NULL OR office_longitude IS NULL) AS "no_office!"
           FROM village WHERE id = 1"#
    )
    .fetch_optional(db)
    .await
    .context("reading the village's completeness")?;
    let Some(village) = village else {
        return Ok(items);
    };
    let plain = |code| IncompleteItem { code, hamlet: None };
    if village.no_logo {
        items.push(plain(IncompleteCode::LogoMissing));
    }
    if village.no_missions {
        items.push(plain(IncompleteCode::MissionsMissing));
    }
    if government::village_head(db).await?.current.is_none() {
        items.push(plain(IncompleteCode::VillageHeadMissing));
    }
    if village.no_office {
        items.push(plain(IncompleteCode::OfficeLocationMissing));
    }
    let hamlets = sqlx::query_scalar!(
        r#"SELECT h.name AS "name!" FROM region_units h
           WHERE h.level = 'hamlet' AND h.is_active
             AND NOT EXISTS (
                 SELECT 1 FROM positions p
                 JOIN tenures t ON t.position_id = p.id AND t.ends_on IS NULL
                 WHERE p.hamlet_id = h.id AND p.kind = 'hamlet_head' AND p.is_active)
           ORDER BY h.position, h.id"#
    )
    .fetch_all(db)
    .await
    .context("finding Hamlets without a head")?;
    items.extend(hamlets.into_iter().map(|name| IncompleteItem {
        code: IncompleteCode::HamletHeadMissing,
        hamlet: Some(name),
    }));
    Ok(items)
}

async fn ending_announcements(db: &PgPool, today: Date) -> anyhow::Result<Vec<EndingAnnouncement>> {
    let last = today + Duration::days(ENDING_DAYS);
    let rows = sqlx::query!(
        r#"SELECT c.id AS "id: ContentId", c.title, a.ends_on
           FROM content_items c JOIN announcements a ON a.item_id = c.id
           WHERE c.kind = 'announcement' AND c.status = 'published'
             AND a.starts_on <= $1 AND a.ends_on >= $1 AND a.ends_on <= $2
           ORDER BY a.ends_on, c.id"#,
        today,
        last
    )
    .fetch_all(db)
    .await
    .context("finding Announcements about to end")?;
    Ok(rows
        .into_iter()
        .map(|row| EndingAnnouncement {
            id: row.id,
            title: row.title,
            ends_on: row.ends_on,
            days_left: (row.ends_on - today).whole_days(),
        })
        .collect())
}

async fn active_users(db: &PgPool) -> anyhow::Result<ActiveUsers> {
    let row = sqlx::query!(
        r#"SELECT count(*) FILTER (WHERE is_active) AS "active!", count(*) AS "total!"
           FROM users"#
    )
    .fetch_one(db)
    .await
    .context("counting Users")?;
    Ok(ActiveUsers {
        active: row.active,
        total: row.total,
    })
}

/// The progress per RT before the lock, and what waits after it. Neither while
/// nothing may be shown: the switch is off, or the database holds the other
/// kind of data.
async fn population(
    app: &AppState,
    zone: TimeZone,
) -> anyhow::Result<(Option<Progress>, Option<Waiting>)> {
    let Showing::Open(mode) = Showing::of(app).await? else {
        return Ok((None, None));
    };
    let locked = state::status(&app.db, mode).await?.locked;
    let progress = progress::progress(&app.db).await?;
    if !locked {
        return Ok((Some(progress), None));
    }
    let today = announcements::today(zone, app.clock.now());
    let waiting = Waiting {
        months: months::waiting(&app.db, today).await?,
        without_nik: progress.rts.iter().map(|rt| rt.missing.nik).sum(),
        without_card_number: progress.rts.iter().map(|rt| rt.missing.card_number).sum(),
    };
    Ok((None, Some(waiting)))
}

/// Build the dashboard for `user`.
///
/// # Errors
/// Fails when a query fails.
pub async fn get(state: &AppState, user: &CurrentUser) -> Result<Dashboard, ApiError> {
    let db = &state.db;
    let publisher = has(user, Permission::ContentPublish);
    let writer = has(user, Permission::ContentWrite);
    let zone = village::time_zone(db).await?;
    let (population, population_waiting) = if has(user, Permission::ResidentWrite) {
        population(state, zone).await?
    } else {
        (None, None)
    };
    Ok(Dashboard {
        village: village_card(db).await?,
        pending_content: if publisher {
            Some(pending_content(db).await?)
        } else {
            None
        },
        my_content: if writer && !publisher {
            Some(my_content(db, user).await?)
        } else {
            None
        },
        incomplete_village: if has(user, Permission::VillageManage) {
            Some(incomplete_village(db).await?)
        } else {
            None
        },
        ending_announcements: if writer || publisher {
            let today = announcements::today(zone, state.clock.now());
            Some(ending_announcements(db, today).await?)
        } else {
            None
        },
        welcome_warning: if publisher {
            welcome::warning(db).await?
        } else {
            None
        },
        recent_changes: if has(user, Permission::AuditRead) {
            let filter = AuditFilter {
                actor: None,
                action: None,
                object_type: None,
                from: None,
                to: None,
                before: None,
                limit: RECENT,
            };
            let reader = AuditReader::of(state, user).await?;
            Some(audit::list(db, &filter, zone.utc_offset(), reader).await?)
        } else {
            None
        },
        active_users: if has(user, Permission::UserManage) {
            Some(active_users(db).await?)
        } else {
            None
        },
        population,
        population_waiting,
    })
}
