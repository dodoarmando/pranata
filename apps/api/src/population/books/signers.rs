//! Who signs a book (D-86): the village head and the village secretary, unless
//! the User picks other Officials.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;

use crate::{
    ApiError,
    government::{
        TenureKind,
        positions::PositionKind,
        tenures::{self, TenureStatus},
    },
    ids::TenureId,
    print::Paper,
};

/// How the title of a village secretary's Position begins. It has no kind of its
/// own among the Positions.
const SECRETARY: &str = "sekretaris";
/// The title on the paper while there is no such Position.
const SECRETARY_TITLE: &str = "Sekretaris Desa";

/// An Official who can sign, by the active Tenure they sign under.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct SignerChoice {
    pub tenure: TenureId,
    pub name: String,
    /// Of the Position, without "Pj." or "Plt.", which `kind` tells.
    pub title: String,
    pub kind: TenureKind,
}

/// Everyone who can sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct Signers {
    /// `null` while nobody holds the Position.
    pub village_head: Option<SignerChoice>,
    /// Whoever holds the first Position whose name begins with "Sekretaris";
    /// `null` while nobody does.
    pub secretary: Option<SignerChoice>,
    /// In the order of the Positions.
    pub others: Vec<SignerChoice>,
}

/// The paper of a book and who signs it.
#[derive(Debug, Clone, Copy, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SignedPaper {
    /// F4 unless said otherwise.
    pub paper: Paper,
    /// Who signs on the left, by an active Tenure. The village head when left
    /// out or `null`, and a line to sign on when there is none.
    pub village_head: Option<TenureId>,
    /// Who signs on the right, as `village_head`, or the village secretary.
    pub secretary: Option<TenureId>,
}

/// A signature on the paper.
#[derive(Debug, Clone, Serialize)]
pub(super) struct Signature {
    pub title: String,
    /// `None` leaves a line to write on.
    pub name: Option<String>,
}

impl From<SignerChoice> for Signature {
    fn from(signer: SignerChoice) -> Self {
        Self {
            title: format!("{}{}", signer.kind.prefix(), signer.title),
            name: Some(signer.name),
        }
    }
}

/// Everyone with an active Tenure, and who signs unless someone else is chosen.
///
/// # Errors
/// Fails when a query fails.
pub async fn signers(db: &PgPool) -> Result<Signers, ApiError> {
    let mut signers = Signers {
        village_head: None,
        secretary: None,
        others: Vec::new(),
    };
    for tenure in tenures::list(db, Some(TenureStatus::Active)).await? {
        let position = tenure.position;
        let signer = SignerChoice {
            tenure: tenure.id,
            name: tenure.official.name,
            title: position.title,
            kind: tenure.kind,
        };
        let is_secretary = position.kind == PositionKind::Other
            && signer.title.to_lowercase().starts_with(SECRETARY);
        if position.kind == PositionKind::VillageHead {
            signers.village_head = Some(signer);
        } else if is_secretary && signers.secretary.is_none() {
            signers.secretary = Some(signer);
        } else {
            signers.others.push(signer);
        }
    }
    Ok(signers)
}

/// The two signatures of `paper`, the village head's first.
///
/// # Errors
/// 422 `signer_inactive` for a Tenure that ended or that there is not.
pub(super) async fn signatures(
    db: &PgPool,
    paper: &SignedPaper,
) -> Result<[Signature; 2], ApiError> {
    let signers = signers(db).await?;
    let everyone = || {
        let offices = [&signers.village_head, &signers.secretary];
        offices.into_iter().flatten().chain(&signers.others)
    };
    let chosen = |tenure: Option<TenureId>, holder: &Option<SignerChoice>| match tenure {
        None => Ok(holder.clone()),
        Some(tenure) => everyone()
            .find(|signer| signer.tenure == tenure)
            .cloned()
            .map(Some)
            .ok_or(ApiError::Unprocessable("signer_inactive")),
    };
    let village_head = chosen(paper.village_head, &signers.village_head)?;
    let secretary = chosen(paper.secretary, &signers.secretary)?;
    let unnamed = |title: String| Signature { title, name: None };
    Ok([
        match village_head {
            Some(signer) => signer.into(),
            None => unnamed(village_head_title(db).await?),
        },
        match secretary {
            Some(signer) => signer.into(),
            None => unnamed(secretary_title(db).await?),
        },
    ])
}

/// What the Village calls its head, whom not every region calls "Kepala Desa".
async fn village_head_title(db: &PgPool) -> anyhow::Result<String> {
    sqlx::query_scalar!(r#"SELECT name AS "name!" FROM positions WHERE kind = 'village_head'"#)
        .fetch_one(db)
        .await
        .context("reading the title of the village head")
}

/// What the Village calls its secretary.
async fn secretary_title(db: &PgPool) -> anyhow::Result<String> {
    let title = sqlx::query_scalar!(
        r#"SELECT name AS "name!" FROM positions
           WHERE kind = 'other' AND is_active AND starts_with(lower(name), $1)
           ORDER BY position, id LIMIT 1"#,
        SECRETARY
    )
    .fetch_optional(db)
    .await
    .context("reading the title of the village secretary")?;
    Ok(title.unwrap_or_else(|| SECRETARY_TITLE.to_owned()))
}
