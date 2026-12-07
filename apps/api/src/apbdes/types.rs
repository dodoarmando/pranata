//! The request and response types of the `APBDes` Summary.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{
    amounts::{Amounts, AmountsInput},
    compute::Totals,
};
use crate::ids::ApbdesVersionId;

/// One version of a fiscal year's budget.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApbdesVersion {
    pub id: ApbdesVersionId,
    /// 1 is the initial `APBDes`, later numbers are amendments (Perubahan).
    pub number: i16,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub adopted_on: String,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The cumulative realisation of one semester.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApbdesRealisation {
    /// 1 (up to 30 June) or 2 (up to 31 December).
    pub semester: i16,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// What a warning says about a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WarningKind {
    /// The realisation exceeds the latest version's budget.
    Overrun,
    /// Cumulative Semester II is below Semester I.
    Decreased,
}

/// A line that looks wrong. A warning, never an error (D-27).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct ApbdesWarning {
    /// The semester whose realisation is suspect.
    pub semester: i16,
    /// The line key, such as `income.pad`.
    pub line: String,
    pub kind: WarningKind,
}

/// A fiscal year as the admin screen shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct ApbdesYear {
    pub fiscal_year: i16,
    /// By number.
    pub versions: Vec<ApbdesVersion>,
    /// By semester.
    pub realisations: Vec<ApbdesRealisation>,
    pub warnings: Vec<ApbdesWarning>,
}

/// A version in the list of years.
#[derive(Debug, Serialize, ToSchema)]
pub struct VersionRef {
    pub id: ApbdesVersionId,
    pub number: i16,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub adopted_on: String,
}

/// A fiscal year in the admin list.
#[derive(Debug, Serialize, ToSchema)]
pub struct ApbdesYearSummary {
    pub fiscal_year: i16,
    pub versions: Vec<VersionRef>,
    /// The semesters with a realisation.
    pub semesters: Vec<i16>,
}

/// A new version, or a correction of one.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewApbdesVersion {
    /// `YYYY-MM-DD`: in the fiscal year or the year before, and not before the
    /// previous version's date.
    #[schema(format = Date)]
    pub adopted_on: String,
    pub amounts: AmountsInput,
}

/// The whole version as an Administrator edited it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApbdesVersionUpdate {
    #[schema(format = Date)]
    pub adopted_on: String,
    pub amounts: AmountsInput,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The cumulative amounts of a semester.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ApbdesRealisationInput {
    pub amounts: AmountsInput,
    /// `null` (or absent) creates the semester's realisation; otherwise the
    /// value received with it.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub updated_at: Option<OffsetDateTime>,
}

/// A line of the public page with its share, in basis points.
#[derive(Debug, Serialize, ToSchema)]
pub struct LineShare {
    pub line: String,
    /// Hundredths of a percent.
    pub basis_points: i64,
}

/// A line of the realisation with its percentage of the budget line.
#[derive(Debug, Serialize, ToSchema)]
pub struct LineRealisation {
    pub line: String,
    /// Basis points of the budget line; null when the budget line is zero.
    pub value: Option<i64>,
}

/// The version on the public page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicVersion {
    pub number: i16,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub adopted_on: String,
}

/// The latest recorded semester on the public page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicRealisation {
    pub semester: i16,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Each line against the version's budget.
    pub basis_points: Vec<LineRealisation>,
}

/// A fiscal year on the public site.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicApbdes {
    pub fiscal_year: i16,
    /// Every year with a version, newest first.
    pub years: Vec<i16>,
    /// The latest version.
    pub version: PublicVersion,
    pub amounts: Amounts,
    pub totals: Totals,
    /// Each spending line against total spending.
    pub spending_shares: Vec<LineShare>,
    pub realisation: Option<PublicRealisation>,
}
