//! The public page of a fiscal year.

use anyhow::Context;
use sqlx::PgPool;

use super::{
    compute::basis_points,
    store::{year_in, year_not_found},
    types::{LineRealisation, LineShare, PublicApbdes, PublicRealisation, PublicVersion},
};
use crate::ApiError;

/// Lines that make up the spending shares of the public page.
const SPENDING_LINES: [&str; 5] = [
    "spending.governance",
    "spending.development",
    "spending.community",
    "spending.empowerment",
    "spending.emergency",
];

/// The public page of a year: the newest with a version unless `year` is given.
///
/// # Errors
/// 404 `apbdes_year_not_found`.
pub async fn public(db: &PgPool, year: Option<i16>) -> Result<PublicApbdes, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let mut years: Vec<i16> = sqlx::query_scalar!(
        "SELECT DISTINCT fiscal_year FROM apbdes_versions ORDER BY fiscal_year DESC"
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the apbdes years")?;
    let chosen = match year {
        Some(year) => years.contains(&year).then_some(year),
        None => years.first().copied(),
    }
    .ok_or_else(year_not_found)?;
    let shown = year_in(&mut conn, chosen)
        .await?
        .ok_or_else(year_not_found)?;
    let version = shown.versions.last().ok_or_else(year_not_found)?;
    let spending = version.totals.spending;
    let spending_shares = version
        .amounts
        .lines()
        .into_iter()
        .filter(|(key, _)| SPENDING_LINES.contains(key))
        .map(|(key, value)| LineShare {
            line: key.to_owned(),
            basis_points: basis_points(value, spending).unwrap_or(0),
        })
        .collect();
    let realisation = shown.realisations.last().map(|real| PublicRealisation {
        semester: real.semester,
        amounts: real.amounts,
        totals: real.totals,
        basis_points: real
            .amounts
            .lines()
            .into_iter()
            .zip(version.amounts.lines())
            .map(|((key, value), (_, budget))| LineRealisation {
                line: key.to_owned(),
                value: basis_points(value, budget),
            })
            .collect(),
    });
    years.sort_unstable_by(|a, b| b.cmp(a));
    Ok(PublicApbdes {
        fiscal_year: chosen,
        years,
        version: PublicVersion {
            number: version.number,
            adopted_on: version.adopted_on.clone(),
        },
        amounts: version.amounts,
        totals: version.totals,
        spending_shares,
        realisation,
    })
}
