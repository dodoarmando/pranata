//! Finding people and Families (D-75): by part of a name with small typos, by
//! a complete number, and by what is recorded about them. A search travels in
//! the request's body and is written down nowhere (D-70).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::Date;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    FamilyRef,
    families::{ResidentState, refs, snapshot},
    lists::{Citizenship, Education, MaritalStatus, Relationship, Religion, Sex},
    numbers::Number16,
    progress::{FamilyRow, family_rows},
};
use crate::{
    ApiError, FieldError,
    content::iso_date_opt,
    ids::{FamilyId, ResidentId},
    writes::invalid,
};

/// Rows per page.
const PAGE: usize = 50;
const PAGE_MAX: usize = 1_000_000;
/// As long as a name may be.
const TEXT_MAX: usize = 100;
const AGE_MAX: i16 = 150;
/// The least word similarity that counts as a typo of a name, as in the
/// public search.
const SIMILARITY_MIN: f32 = 0.5;

/// What a Resident's NIK is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NikState {
    /// Not known yet.
    Missing,
    /// It says another birth date or sex than what is recorded.
    Mismatch,
}

/// Which Residents to find. What is left out asks for nothing, and everything
/// else has to be true at once.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ResidentFilter {
    /// Part of a name, or a complete NIK or family card number; at most 100
    /// characters.
    pub text: Option<String>,
    pub hamlet_id: Option<Uuid>,
    pub rw_id: Option<Uuid>,
    pub rt_id: Option<Uuid>,
    pub sex: Option<Sex>,
    /// In full years on the Village's today, this one included. Who has no
    /// birth date is not found by age.
    pub age_from: Option<i16>,
    /// Included too.
    pub age_to: Option<i16>,
    pub religion: Option<Religion>,
    pub education: Option<Education>,
    /// The number of an occupation in the list.
    pub occupation: Option<i16>,
    pub marital_status: Option<MaritalStatus>,
    pub citizenship: Option<Citizenship>,
    pub relationship: Option<Relationship>,
    /// `active` when left out.
    pub state: Option<ResidentState>,
    pub nik: Option<NikState>,
}

/// Which Families to find, likewise.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct FamilyFilter {
    /// Part of a member's name, or a complete NIK or family card number; at
    /// most 100 characters.
    pub text: Option<String>,
    pub hamlet_id: Option<Uuid>,
    pub rw_id: Option<Uuid>,
    pub rt_id: Option<Uuid>,
    /// Only those without a family card number.
    pub card_number_missing: bool,
    /// Only those that changed after their RT was ticked.
    pub changed_since_check: bool,
}

/// A filter and the page of its answer, from 1.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ResidentSearch {
    pub filter: ResidentFilter,
    #[schema(minimum = 1)]
    pub page: Option<usize>,
}

/// As [`ResidentSearch`].
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct FamilySearch {
    pub filter: FamilyFilter,
    #[schema(minimum = 1)]
    pub page: Option<usize>,
}

/// 50 Residents a page.
#[derive(Debug, Serialize, ToSchema)]
pub struct ResidentPage {
    /// On all pages.
    pub total: i64,
    pub residents: Vec<ResidentRow>,
}

/// A Resident in a list, the NIK masked (D-68).
#[derive(Debug, Serialize, ToSchema)]
pub struct ResidentRow {
    pub id: ResidentId,
    pub name: String,
    pub sex: Sex,
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub birth_date: Option<Date>,
    /// In full years on the Village's today.
    pub age: Option<i16>,
    pub relationship: Relationship,
    pub nik_masked: Option<String>,
    /// The NIK says another birth date or sex.
    pub nik_mismatch: bool,
    pub state: ResidentState,
    pub family: FamilyRef,
}

/// 50 Families a page.
#[derive(Debug, Serialize, ToSchema)]
pub struct FamilyPage {
    /// On all pages.
    pub total: i64,
    pub families: Vec<FamilyRow>,
}

/// What the search box holds. A number is compared with numbers only, and
/// never in part, so that a masked one cannot be guessed digit by digit.
#[derive(Default)]
struct Text<'a> {
    name: Option<&'a str>,
    number: Option<Number16>,
}

impl<'a> Text<'a> {
    fn of(text: Option<&'a str>) -> Self {
        let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
            return Self::default();
        };
        // As on a card, where the digits may stand in groups.
        let joined: String = text.split_whitespace().collect();
        match Number16::parse(&joined) {
            Some(number) => Self {
                name: None,
                number: Some(number),
            },
            None => Self {
                name: Some(text),
                number: None,
            },
        }
    }

    fn number(&self) -> Option<&str> {
        self.number.as_ref().map(Number16::as_str)
    }
}

fn check_text(text: Option<&str>) -> Option<FieldError> {
    text.is_some_and(|text| text.trim().chars().count() > TEXT_MAX)
        .then(|| invalid("text", "text_too_long"))
}

impl ResidentFilter {
    /// Whether the filter can be asked at all.
    ///
    /// # Errors
    /// 422 `validation_failed` (`text`/`text_too_long`, `age_from` or
    /// `age_to`/`invalid`, `age_to`/`age_range`).
    pub fn check(&self) -> Result<(), ApiError> {
        let mut errors: Vec<FieldError> = check_text(self.text.as_deref()).into_iter().collect();
        for (field, age) in [("age_from", self.age_from), ("age_to", self.age_to)] {
            if age.is_some_and(|age| !(0..=AGE_MAX).contains(&age)) {
                errors.push(invalid(field, "invalid"));
            }
        }
        if errors.is_empty()
            && let (Some(from), Some(to)) = (self.age_from, self.age_to)
            && from > to
        {
            errors.push(invalid("age_to", "age_range"));
        }
        refused(errors)
    }
}

fn refused(errors: Vec<FieldError>) -> Result<(), ApiError> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// The part of `found` on `page`.
fn on_page<T>(found: &[T], page: Option<usize>) -> Result<&[T], ApiError> {
    let page = page.unwrap_or(1);
    if !(1..=PAGE_MAX).contains(&page) {
        return Err(ApiError::Validation(vec![invalid("page", "invalid")]));
    }
    let start = ((page - 1) * PAGE).min(found.len());
    Ok(&found[start..found.len().min(start + PAGE)])
}

/// What both searches need until their transaction ends: the threshold that
/// `%>` reads, and a plan for each filter of its own. A plan made for any
/// filter could not use the index on names.
async fn prepare(conn: &mut PgConnection) -> anyhow::Result<()> {
    sqlx::query!(
        r#"SELECT set_config('pg_trgm.word_similarity_threshold', $1, true) AS "threshold!",
                  set_config('plan_cache_mode', 'force_custom_plan', true) AS "plan!""#,
        SIMILARITY_MIN.to_string(),
    )
    .fetch_one(conn)
    .await
    .context("preparing a search")?;
    Ok(())
}

/// Everyone who matches `filter`, which has to be [checked] before: best match
/// first when it has a name, then by name. `today` is the Village's. Call it
/// in a transaction, which is as long as its settings last.
///
/// [checked]: ResidentFilter::check
///
/// # Errors
/// Fails when a query fails.
pub async fn matching(
    conn: &mut PgConnection,
    filter: &ResidentFilter,
    today: Date,
) -> anyhow::Result<Vec<ResidentId>> {
    prepare(conn).await?;
    let text = Text::of(filter.text.as_deref());
    let found = sqlx::query_file_scalar!(
        "src/population/search_residents.sql",
        filter.state.unwrap_or(ResidentState::Active).as_str(),
        text.name,
        text.number(),
        filter.hamlet_id,
        filter.rw_id,
        filter.rt_id,
        filter.sex.map(Sex::as_str),
        filter.age_from,
        filter.age_to,
        today,
        filter.religion.map(Religion::as_str),
        filter.education.map(Education::as_str),
        filter.occupation,
        filter.marital_status.map(MaritalStatus::as_str),
        filter.citizenship.map(Citizenship::as_str),
        filter.relationship.map(Relationship::as_str),
        filter.nik == Some(NikState::Missing),
        filter.nik == Some(NikState::Mismatch),
    )
    .fetch_all(conn)
    .await
    .context("searching residents")?;
    Ok(found.into_iter().map(ResidentId).collect())
}

/// One page of the Residents who match, numbers masked.
///
/// # Errors
/// 422 `validation_failed`.
pub async fn residents(
    db: &PgPool,
    today: Date,
    input: &ResidentSearch,
) -> Result<ResidentPage, ApiError> {
    input.filter.check()?;
    let mut tx = snapshot(db).await?;
    let found = matching(&mut tx, &input.filter, today).await?;
    let shown = on_page(&found, input.page)?;
    Ok(ResidentPage {
        total: found.len().try_into().context("counting residents")?,
        residents: resident_rows(&mut tx, shown, today).await?,
    })
}

/// `residents` as lists show them, in the order given.
async fn resident_rows(
    conn: &mut PgConnection,
    residents: &[ResidentId],
    today: Date,
) -> anyhow::Result<Vec<ResidentRow>> {
    let ids: Vec<Uuid> = residents.iter().map(|resident| resident.0).collect();
    let rows = sqlx::query!(
        r#"SELECT id, family_id, name, sex, birth_date, relationship, nik, nik_mismatch, state,
                  date_part('year', age($2::date::timestamp, birth_date::timestamp))::smallint
                      AS age
           FROM residents WHERE id = ANY($1) ORDER BY array_position($1, id)"#,
        &ids,
        today,
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading the residents of a list")?;
    let families: Vec<FamilyId> = rows.iter().map(|row| FamilyId(row.family_id)).collect();
    let families = refs(conn, &families).await?;
    rows.into_iter()
        .map(|row| {
            Ok(ResidentRow {
                id: ResidentId(row.id),
                sex: Sex::from_word(&row.sex).context("unknown stored sex")?,
                birth_date: row.birth_date,
                age: row.age,
                // As a word of a newer release reads everywhere (D-50).
                relationship: Relationship::from_word(&row.relationship)
                    .unwrap_or(Relationship::Other),
                nik_masked: row
                    .nik
                    .as_deref()
                    .and_then(Number16::parse)
                    .map(|nik| nik.masked()),
                nik_mismatch: row.nik_mismatch,
                state: ResidentState::from_db(&row.state)?,
                family: families
                    .get(&row.family_id)
                    .cloned()
                    .context("a Resident's Family is gone")?,
                name: row.name,
            })
        })
        .collect()
}

/// One page of the Families that match, numbers masked.
///
/// # Errors
/// 422 `validation_failed`.
pub async fn families(db: &PgPool, input: &FamilySearch) -> Result<FamilyPage, ApiError> {
    let filter = &input.filter;
    refused(check_text(filter.text.as_deref()).into_iter().collect())?;
    let text = Text::of(filter.text.as_deref());
    let mut tx = snapshot(db).await?;
    prepare(&mut tx).await?;
    let found = sqlx::query_file_scalar!(
        "src/population/search_families.sql",
        text.name,
        text.number(),
        filter.hamlet_id,
        filter.rw_id,
        filter.rt_id,
        filter.card_number_missing,
        filter.changed_since_check,
    )
    .fetch_all(&mut *tx)
    .await
    .context("searching families")?;
    let shown = on_page(&found, input.page)?;
    Ok(FamilyPage {
        total: found.len().try_into().context("counting families")?,
        families: family_rows(&mut tx, shown).await?,
    })
}
