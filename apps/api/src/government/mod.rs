//! The Village government: Positions, Officials and Tenures (D-21, D-22).

pub mod officials;
pub mod positions;
pub mod tenures;

pub use tenures::{VillageHead, village_head};

use serde::{Deserialize, Serialize, Serializer};
use time::{Date, format_description::well_known::Iso8601};
use utoipa::ToSchema;

use crate::{
    ids::{OfficialId, TenureId},
    media::MediaRef,
};

/// An Official as other screens refer to them.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OfficialRef {
    pub id: OfficialId,
    pub name: String,
    pub nipd: Option<String>,
    pub photo: Option<MediaRef>,
}

/// How an Official holds a Position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TenureKind {
    /// Permanently (definitif).
    Definitive,
    /// As a temporary appointee (Pj.).
    Appointee,
    /// As an acting holder (Plt.).
    Acting,
}

impl TenureKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Definitive => "definitive",
            Self::Appointee => "appointee",
            Self::Acting => "acting",
        }
    }

    fn from_db(value: &str) -> anyhow::Result<Self> {
        match value {
            "definitive" => Ok(Self::Definitive),
            "appointee" => Ok(Self::Appointee),
            "acting" => Ok(Self::Acting),
            other => anyhow::bail!("unknown stored tenure kind {other}"),
        }
    }
}

// serde's `serialize_with` hands over a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn iso_date<S: Serializer>(date: &Date, serializer: S) -> Result<S::Ok, S::Error> {
    let text = date
        .format(&Iso8601::DATE)
        .map_err(serde::ser::Error::custom)?;
    serializer.serialize_str(&text)
}

// serde's `serialize_with` hands over a reference.
#[allow(clippy::ref_option, clippy::trivially_copy_pass_by_ref)]
fn iso_date_opt<S: Serializer>(date: &Option<Date>, serializer: S) -> Result<S::Ok, S::Error> {
    match date {
        Some(date) => iso_date(date, serializer),
        None => serializer.serialize_none(),
    }
}

/// The active Tenure of a Position.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct TenureSummary {
    pub id: TenureId,
    pub official: OfficialRef,
    pub kind: TenureKind,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub starts_on: Date,
}

/// A single field error, as the 422 problem lists it.
fn invalid(field: &str, code: &str) -> crate::ApiError {
    crate::ApiError::Validation(vec![crate::FieldError {
        field: field.to_owned(),
        code: code.to_owned(),
    }])
}

async fn enqueue_purge(conn: &mut sqlx::PgConnection) -> Result<i64, crate::ApiError> {
    Ok(crate::jobs::enqueue(
        conn,
        crate::jobs::Job::PurgePublicCache,
        time::OffsetDateTime::now_utc(),
    )
    .await?)
}
