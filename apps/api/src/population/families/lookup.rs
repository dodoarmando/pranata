//! Finding the Families that already have what a form holds, and naming a
//! Family to other records.

use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, format_description::well_known::Iso8601};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{ResidentState, check::present, full};
use crate::{
    ApiError,
    ids::{FamilyId, ResidentId},
    population::{FamilyRef, numbers::Number16, places},
    writes::invalid,
};

/// What a form wants to know about before it is saved. A number is looked up
/// only when it is complete, a name only together with a birth date.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct LookupInput {
    pub card_number: Option<String>,
    pub nik: Option<String>,
    pub name: Option<String>,
    /// `YYYY-MM-DD`.
    #[schema(format = Date)]
    pub birth_date: Option<String>,
    /// The Family being edited, which is not a match of itself.
    pub except_family: Option<FamilyId>,
}

/// By what a Family was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    CardNumber,
    Nik,
    NameAndBirthDate,
}

/// A Family that already has what was looked up. It names the Family, never a
/// number.
#[derive(Debug, Serialize, ToSchema)]
pub struct LookupMatch {
    pub kind: MatchKind,
    pub family: FamilyRef,
    /// Who was found, unless it was by the card number.
    pub resident: Option<FoundResident>,
}

/// Someone who was found. The state tells an Arrival whether they can come
/// back.
#[derive(Debug, Serialize, ToSchema)]
pub struct FoundResident {
    pub id: ResidentId,
    pub name: String,
    pub state: ResidentState,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LookupResult {
    pub matches: Vec<LookupMatch>,
}

/// What the screens show of each of `families`: its head and its place.
///
/// # Errors
/// Fails when a query fails.
pub async fn refs(
    conn: &mut PgConnection,
    families: &[FamilyId],
) -> anyhow::Result<HashMap<Uuid, FamilyRef>> {
    let ids: Vec<Uuid> = families.iter().map(|family| family.0).collect();
    let rows = sqlx::query!(
        r#"SELECT f.id, f.rt_id, h.name AS "head_name?"
           FROM families f
           LEFT JOIN residents h
               ON h.family_id = f.id AND h.relationship = 'head' AND h.state = 'active'
           WHERE f.id = ANY($1)"#,
        &ids
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the families")?;
    let rts: Vec<Uuid> = rows.iter().map(|row| row.rt_id).collect();
    let places = places(conn, &rts).await?;
    rows.into_iter()
        .map(|row| {
            let place = places
                .get(&row.rt_id)
                .cloned()
                .context("a Family's RT has no place")?;
            Ok((
                row.id,
                FamilyRef {
                    id: FamilyId(row.id),
                    head_name: row.head_name,
                    place,
                },
            ))
        })
        .collect()
}

/// The Families that already have a card number, a NIK, or someone with the
/// same name and birth date, and who that is. An incomplete number finds
/// nothing, so that a masked one cannot be guessed digit by digit (D-75).
///
/// # Errors
/// 422 `validation_failed` (field `birth_date`, code `invalid`).
pub async fn lookup(db: &PgPool, input: LookupInput) -> Result<LookupResult, ApiError> {
    let number = |text: &Option<String>| {
        present(text.as_deref())
            .and_then(Number16::parse)
            .map(|number| full(&number))
    };
    let birth_date = present(input.birth_date.as_deref())
        .map(|text| Date::parse(text, &Iso8601::DATE))
        .transpose()
        .map_err(|_| ApiError::Validation(vec![invalid("birth_date", "invalid")]))?;
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    let found = sqlx::query!(
        r#"SELECT 1 AS "kind!", id AS "family_id!", NULL::uuid AS "resident_id?",
                  NULL AS "name?", NULL AS "state?"
           FROM families WHERE card_number = $1
           UNION ALL
           SELECT 2, family_id, id, name, state FROM residents WHERE nik = $2
           UNION ALL
           SELECT 3, family_id, id, name, state FROM residents
           WHERE pranata_unaccent(lower(name)) = pranata_unaccent(lower($3)) AND birth_date = $4
             AND NOT entry_voided
           ORDER BY 1, 2, 3"#,
        number(&input.card_number),
        number(&input.nik),
        present(input.name.as_deref()),
        birth_date,
    )
    .fetch_all(&mut *conn)
    .await
    .context("looking up the families")?;
    let found: Vec<(MatchKind, FamilyId, Option<FoundResident>)> = found
        .into_iter()
        .filter(|row| Some(FamilyId(row.family_id)) != input.except_family)
        .map(|row| {
            let kind = match row.kind {
                1 => MatchKind::CardNumber,
                2 => MatchKind::Nik,
                _ => MatchKind::NameAndBirthDate,
            };
            let resident = match (row.resident_id, row.name, row.state) {
                (Some(id), Some(name), Some(state)) => Some(FoundResident {
                    id: ResidentId(id),
                    name,
                    state: ResidentState::from_db(&state)?,
                }),
                _ => None,
            };
            Ok((kind, FamilyId(row.family_id), resident))
        })
        .collect::<anyhow::Result<_>>()?;
    let ids: Vec<FamilyId> = found.iter().map(|(_, family, _)| *family).collect();
    let refs = refs(&mut conn, &ids).await?;
    Ok(LookupResult {
        matches: found
            .into_iter()
            .filter_map(|(kind, family, resident)| {
                let family = refs.get(&family.0).cloned()?;
                Some(LookupMatch {
                    kind,
                    family,
                    resident,
                })
            })
            .collect(),
    })
}
