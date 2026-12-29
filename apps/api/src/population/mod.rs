//! Population data: the Residents and Families of the Village. It is switched
//! on per Installation (D-65); every endpoint stands behind
//! [`access::Population`], and every write starts with one of the `begin`
//! functions of [`state`].

use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use time::{Date, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::ids::FamilyId;

pub mod access;
pub mod baseline;
pub mod books;
pub mod changes;
pub mod events;
pub mod families;
pub mod figures;
pub mod history;
pub mod import;
pub mod lists;
pub mod months;
pub mod numbers;
pub mod prints;
pub mod progress;
pub mod published;
pub mod recap;
pub mod search;
pub mod state;
pub mod stays;
pub mod summaries;

use lists::{Citizenship, Sex};

/// An RT and what it lies in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Place {
    pub rt_id: Uuid,
    pub rt: i16,
    /// `null` when the Village has no RW level.
    pub rw_id: Option<Uuid>,
    /// As `rw_id`.
    pub rw: Option<i16>,
    pub hamlet_id: Uuid,
    pub hamlet: String,
}

/// A Family as other records name it: by its head and its place, never by a
/// number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct FamilyRef {
    pub id: FamilyId,
    /// `null` when nobody active is recorded as its head.
    pub head_name: Option<String>,
    pub place: Place,
}

/// One person as a stored month counts them, and as the next one opens with
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Counted {
    pub family: FamilyId,
    /// Where that Family is.
    pub hamlet: Uuid,
    pub sex: Sex,
    pub citizenship: Citizenship,
}

/// What tells a repeated save from another one with the same id.
fn digest(content: &impl Serialize) -> anyhow::Result<Vec<u8>> {
    let content = serde_json::to_vec(content).context("serializing a save")?;
    Ok(Sha256::digest(content).to_vec())
}

/// A `YYYY-MM-DD` of a request.
fn day<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Date, D::Error> {
    let text = String::deserialize(deserializer)?;
    Date::parse(&text, &Iso8601::DATE).map_err(serde::de::Error::custom)
}

/// As [`day`], or `null`.
fn day_opt<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Date>, D::Error> {
    #[derive(Deserialize)]
    struct Day(#[serde(deserialize_with = "day")] Date);
    Ok(Option::<Day>::deserialize(deserializer)?.map(|Day(date)| date))
}

/// The places of `rts`, by RT id. An id that is no RT is left out.
///
/// # Errors
/// Fails when the query fails.
pub async fn places(conn: &mut PgConnection, rts: &[Uuid]) -> anyhow::Result<HashMap<Uuid, Place>> {
    let places = sqlx::query_as!(
        Place,
        r#"SELECT rt.id AS rt_id, rt.number AS "rt!", rw.id AS "rw_id?",
                  rw.number AS "rw?", h.id AS hamlet_id, h.name AS "hamlet!"
           FROM region_units rt
           LEFT JOIN region_units rw ON rw.id = rt.parent_id AND rw.level = 'rw'
           JOIN region_units h ON h.id = COALESCE(rw.parent_id, rt.parent_id)
           WHERE rt.level = 'rt' AND rt.id = ANY($1)"#,
        rts
    )
    .fetch_all(conn)
    .await
    .context("reading the places")?;
    Ok(places
        .into_iter()
        .map(|place| (place.rt_id, place))
        .collect())
}
