//! The village map: office location, facts, the four borders and the uploaded
//! boundary (D-57). Every write holds its change, Audit Entry and cache purge
//! job in one transaction and returns the job's id. The map has its own
//! `map_updated_at` for stale-write checks, apart from profile and settings.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{
    boundary::{self, BoundaryError},
    landmarks::{self, Landmark},
    settings::TileSource,
};
use crate::writes::{self, Outcome, enqueue_purge, invalid};
use crate::{
    ApiError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    government::tenures,
};

const BORDER_MAX: usize = 200;
const ELEVATION_MIN: i32 = -100;
const ELEVATION_MAX: i32 = 5000;

/// A WGS 84 point in decimal degrees.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LatLng {
    /// -12 to 7.
    pub latitude: f64,
    /// 94 to 142.
    pub longitude: f64,
}

/// What lies beyond each side of the village.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Borders {
    /// At most 200 characters; blank means none.
    pub north: Option<String>,
    pub east: Option<String>,
    pub south: Option<String>,
    pub west: Option<String>,
}

/// The facts of the village, in fixed integer units.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VillageFacts {
    /// Area in square metres, above 0.
    pub area_m2: Option<i64>,
    /// Elevation in metres, -100 to 5000.
    pub elevation_m: Option<i32>,
    /// Distance to the district office in metres, 0 or more.
    pub district_office_distance_m: Option<i32>,
    #[serde(default)]
    pub borders: Borders,
}

/// Where a map's tiles come from and how to credit them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct TileInfo {
    /// With `{z}`, `{x}` and `{y}` placeholders.
    pub url_template: String,
    /// HTML to show on the map.
    pub attribution: String,
    pub max_zoom: u8,
}

impl TileInfo {
    #[must_use]
    pub fn of(source: TileSource) -> Self {
        match source {
            TileSource::Openstreetmap => Self {
                url_template: "https://tile.openstreetmap.org/{z}/{x}/{y}.png".to_owned(),
                attribution: "© <a href=\"https://www.openstreetmap.org/copyright\">OpenStreetMap</a>"
                    .to_owned(),
                max_zoom: 19,
            },
            TileSource::EsriWorldImagery => Self {
                url_template: "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}"
                    .to_owned(),
                attribution: "Tiles © Esri — Source: Esri, Vantor, Earthstar Geographics, and the GIS User Community"
                    .to_owned(),
                max_zoom: 19,
            },
        }
    }
}

/// The map as the admin screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct VillageMap {
    pub office: Option<LatLng>,
    pub facts: VillageFacts,
    /// A `GeoJSON` Polygon or `MultiPolygon`; `null` until one is uploaded.
    #[schema(value_type = Option<Object>)]
    pub boundary: Option<Value>,
    pub tile: TileInfo,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// In order, inactive ones included.
    pub landmarks: Vec<Landmark>,
}

/// The edit an Administrator submits for the office and the facts.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MapUpdate {
    /// The office's location, or `null` for none.
    pub office: Option<LatLng>,
    pub facts: VillageFacts,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// One Hamlet in the public region summary.
#[derive(Debug, Serialize, ToSchema)]
pub struct HamletSummary {
    /// Without the Hamlet term.
    pub name: String,
    /// The name of the Official heading the Hamlet.
    pub head: Option<String>,
}

/// How the village is divided, active units only.
#[derive(Debug, Serialize, ToSchema)]
pub struct RegionSummary {
    pub hamlet_term: String,
    pub hamlets: i64,
    pub rws: i64,
    pub rts: i64,
    /// In the order the Village lists them.
    pub hamlet_list: Vec<HamletSummary>,
}

/// The map on the public site.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicVillageMap {
    pub office: Option<LatLng>,
    /// A Google Maps directions link to the office; `null` without one.
    pub directions_url: Option<String>,
    pub facts: VillageFacts,
    #[schema(value_type = Option<Object>)]
    pub boundary: Option<Value>,
    pub tile: TileInfo,
    /// Active Landmarks only, in order.
    pub landmarks: Vec<Landmark>,
    pub region: RegionSummary,
}

/// The audited fields of the office and facts.
#[derive(Serialize)]
struct Tracked {
    office: Option<LatLng>,
    facts: VillageFacts,
}

/// The stored map columns.
struct Stored {
    office: Option<LatLng>,
    facts: VillageFacts,
    boundary: Option<Value>,
    tile_source: TileSource,
    updated_at: OffsetDateTime,
}

/// Trim a border; blank means none.
fn border(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// The office and facts as they will be stored, or every field error.
fn validated(input: &MapUpdate) -> Result<(Option<LatLng>, VillageFacts), ApiError> {
    let mut errors = Vec::new();
    if input
        .office
        .is_some_and(|office| !boundary::inside_indonesia(office.latitude, office.longitude))
    {
        errors.push(invalid("office", "outside_indonesia"));
    }
    let facts = &input.facts;
    if facts.area_m2.is_some_and(|area| area <= 0) {
        errors.push(invalid("area_m2", "invalid"));
    }
    if facts
        .elevation_m
        .is_some_and(|elevation| !(ELEVATION_MIN..=ELEVATION_MAX).contains(&elevation))
    {
        errors.push(invalid("elevation_m", "invalid"));
    }
    if facts
        .district_office_distance_m
        .is_some_and(|distance| distance < 0)
    {
        errors.push(invalid("district_office_distance_m", "invalid"));
    }
    let borders = Borders {
        north: border(facts.borders.north.as_deref()),
        east: border(facts.borders.east.as_deref()),
        south: border(facts.borders.south.as_deref()),
        west: border(facts.borders.west.as_deref()),
    };
    for (field, value) in [
        ("borders.north", &borders.north),
        ("borders.east", &borders.east),
        ("borders.south", &borders.south),
        ("borders.west", &borders.west),
    ] {
        if value
            .as_ref()
            .is_some_and(|text| text.chars().count() > BORDER_MAX)
        {
            errors.push(invalid(field, "text_too_long"));
        }
    }
    if !errors.is_empty() {
        return Err(ApiError::Validation(errors));
    }
    Ok((
        input.office,
        VillageFacts {
            area_m2: facts.area_m2,
            elevation_m: facts.elevation_m,
            district_office_distance_m: facts.district_office_distance_m,
            borders,
        },
    ))
}

struct Row {
    office_latitude: Option<f64>,
    office_longitude: Option<f64>,
    area_m2: Option<i64>,
    elevation_m: Option<i32>,
    district_office_distance_m: Option<i32>,
    border_north: Option<String>,
    border_east: Option<String>,
    border_south: Option<String>,
    border_west: Option<String>,
    boundary: Option<Value>,
    tile_source: String,
    map_updated_at: OffsetDateTime,
}

impl Row {
    fn stored(self) -> Result<Stored, ApiError> {
        Ok(Stored {
            office: self
                .office_latitude
                .zip(self.office_longitude)
                .map(|(latitude, longitude)| LatLng {
                    latitude,
                    longitude,
                }),
            facts: VillageFacts {
                area_m2: self.area_m2,
                elevation_m: self.elevation_m,
                district_office_distance_m: self.district_office_distance_m,
                borders: Borders {
                    north: self.border_north,
                    east: self.border_east,
                    south: self.border_south,
                    west: self.border_west,
                },
            },
            boundary: self.boundary,
            tile_source: TileSource::from_db(&self.tile_source)?,
            updated_at: self.map_updated_at,
        })
    }
}

/// The stored map; `lock` takes the Village row for update first. Without
/// `boundary` an unlocked read answers none and does not read it: it can be
/// megabytes. A locked read is a write's "before" and always has it.
async fn stored(conn: &mut PgConnection, lock: bool, boundary: bool) -> Result<Stored, ApiError> {
    let row = if lock {
        sqlx::query_as!(
            Row,
            "SELECT office_latitude, office_longitude, area_m2, elevation_m,
                    district_office_distance_m, border_north, border_east,
                    border_south, border_west, boundary, tile_source, map_updated_at
             FROM village WHERE id = 1 FOR UPDATE"
        )
        .fetch_optional(conn)
        .await
    } else {
        sqlx::query_as!(
            Row,
            "SELECT office_latitude, office_longitude, area_m2, elevation_m,
                    district_office_distance_m, border_north, border_east,
                    border_south, border_west,
                    CASE WHEN $1 THEN boundary END AS boundary,
                    tile_source, map_updated_at
             FROM village WHERE id = 1",
            boundary
        )
        .fetch_optional(conn)
        .await
    }
    .context("reading the village map")?
    .ok_or(ApiError::NotFound("village_not_initialized"))?;
    row.stored()
}

/// The map for the admin screen.
///
/// # Errors
/// 404 `village_not_initialized`.
pub async fn get(db: &PgPool) -> Result<VillageMap, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let row = stored(&mut conn, false, true).await?;
    Ok(VillageMap {
        office: row.office,
        facts: row.facts,
        boundary: row.boundary,
        tile: TileInfo::of(row.tile_source),
        updated_at: row.updated_at,
        landmarks: landmarks::list(db, false).await?,
    })
}

/// Replace the office and facts.
///
/// # Errors
/// 422 `validation_failed` (field `office`, code `outside_indonesia`; fields
/// `area_m2`, `elevation_m`, `district_office_distance_m`, code `invalid`;
/// fields `borders.*`, code `text_too_long`); 409 `stale_write` when
/// `updated_at` is not the stored one; 404 `village_not_initialized`.
pub async fn update(
    db: &PgPool,
    actor: crate::ids::UserId,
    input: MapUpdate,
) -> Result<Outcome<VillageMap>, ApiError> {
    let (office, facts) = validated(&input)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let before = stored(&mut tx, true, true).await?;
    if before.updated_at != input.updated_at {
        return Err(ApiError::Conflict("stale_write"));
    }
    let changes = audit::diff(
        &Tracked {
            office: before.office,
            facts: before.facts,
        },
        &Tracked {
            office,
            facts: facts.clone(),
        },
    );
    if changes.is_empty() {
        return writes::unchanged(tx, get(db).await?).await;
    }
    sqlx::query!(
        "UPDATE village
         SET office_latitude = $1, office_longitude = $2, area_m2 = $3,
             elevation_m = $4, district_office_distance_m = $5,
             border_north = $6, border_east = $7, border_south = $8,
             border_west = $9, map_updated_at = clock_timestamp()
         WHERE id = 1",
        office.map(|o| o.latitude),
        office.map(|o| o.longitude),
        facts.area_m2,
        facts.elevation_m,
        facts.district_office_distance_m,
        facts.borders.north,
        facts.borders.east,
        facts.borders.south,
        facts.borders.west,
    )
    .execute(&mut *tx)
    .await
    .context("updating the village map")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: "Village map updated".to_owned(),
            changes,
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the village map")?;
    Ok(Outcome::Changed {
        value: get(db).await?,
        purge_job: Some(job),
    })
}

/// The audit change of a boundary write: only how many positions it held.
fn boundary_change(before: usize, after: usize) -> Vec<FieldChange> {
    vec![FieldChange {
        field: "boundary_positions".to_owned(),
        before: before.into(),
        after: after.into(),
        sensitive: false,
    }]
}

/// Replace the boundary with the uploaded `GeoJSON`, normalised, or remove it
/// with `None`. Removing a boundary that is not there changes nothing and
/// returns no job.
///
/// # Errors
/// 422 `boundary_invalid`, `outside_indonesia` or `boundary_too_complex`; 404
/// `village_not_initialized`.
pub async fn set_boundary(
    db: &PgPool,
    actor: crate::ids::UserId,
    upload: Option<&Value>,
) -> Result<Option<i64>, ApiError> {
    let after = upload
        .map(|geojson| {
            boundary::normalise(geojson).map_err(|error| {
                ApiError::Unprocessable(match error {
                    BoundaryError::Invalid => "boundary_invalid",
                    BoundaryError::OutsideIndonesia => "outside_indonesia",
                    BoundaryError::TooComplex => "boundary_too_complex",
                })
            })
        })
        .transpose()?;
    let mut tx = db.begin().await.context("starting transaction")?;
    let before = stored(&mut tx, true, true).await?.boundary;
    if before.is_none() && after.is_none() {
        return Ok(None);
    }
    sqlx::query!(
        "UPDATE village SET boundary = $1, map_updated_at = clock_timestamp() WHERE id = 1",
        after,
    )
    .execute(&mut *tx)
    .await
    .context("saving the boundary")?;
    let count = |geometry: &Option<Value>| geometry.as_ref().map_or(0, boundary::position_count);
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: "village",
            object_id: "1".to_owned(),
            summary: if after.is_some() {
                "Village boundary replaced"
            } else {
                "Village boundary removed"
            }
            .to_owned(),
            changes: boundary_change(count(&before), count(&after)),
            residents: &[],
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the boundary")?;
    Ok(Some(job))
}

/// Google Maps directions to the office (D-57).
fn directions_url(office: LatLng) -> String {
    format!(
        "https://www.google.com/maps/dir/?api=1&destination={:.6},{:.6}",
        office.latitude, office.longitude
    )
}

/// The map for the public site, with the boundary only when `boundary` asks.
///
/// # Errors
/// 404 `village_not_initialized`.
pub async fn public(db: &PgPool, boundary: bool) -> Result<PublicVillageMap, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let row = stored(&mut conn, false, boundary).await?;
    let hamlet_term = sqlx::query_scalar!("SELECT hamlet_term FROM village WHERE id = 1")
        .fetch_one(&mut *conn)
        .await
        .context("reading the Hamlet term")?;
    let counts = sqlx::query!(
        r#"SELECT level, count(*) AS "n!" FROM region_units
           WHERE is_active GROUP BY level"#
    )
    .fetch_all(&mut *conn)
    .await
    .context("counting the region units")?;
    let count = |level: &str| {
        counts
            .iter()
            .find(|row| row.level == level)
            .map_or(0, |row| row.n)
    };
    let hamlets = sqlx::query!(
        "SELECT id, name FROM region_units
         WHERE level = 'hamlet' AND is_active ORDER BY position, id"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the Hamlets")?;
    drop(conn);
    let heads = tenures::hamlet_heads(db).await?;
    let hamlet_list = hamlets
        .into_iter()
        .map(|hamlet| HamletSummary {
            head: heads.get(&hamlet.id).map(|head| head.name.clone()),
            name: hamlet.name.unwrap_or_default(),
        })
        .collect();
    Ok(PublicVillageMap {
        directions_url: row.office.map(directions_url),
        office: row.office,
        facts: row.facts,
        boundary: row.boundary,
        tile: TileInfo::of(row.tile_source),
        landmarks: landmarks::list(db, true).await?,
        region: RegionSummary {
            hamlet_term,
            hamlets: count("hamlet"),
            rws: count("rw"),
            rts: count("rt"),
            hamlet_list,
        },
    })
}
