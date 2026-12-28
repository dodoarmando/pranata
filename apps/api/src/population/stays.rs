//! Temporary Stays (D-83): people who are in the Village for a while and are no
//! Residents of it. They are recorded before the lock and after it, are never
//! deleted, and no count of the population reads them.

use super::summaries::{
    CORRECTED_STAY, ENDED_STAY, RECORDED_STAY, REVEALED_STAY, Summary, VOIDED_STAY,
};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::{Date, Month, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    access::Mode,
    changes::Now,
    day, day_opt, digest,
    families::{
        check::{ADDRESS_MAX, NAME_MAX, NOTES_MAX, free_text, present, typed_birth_date, valid},
        snapshot,
    },
    lists::{Citizenship, Sex},
    numbers::IdentityNumber,
    search::{check_text, cleaned, on_page, prepare},
    state,
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    content::{iso_date, iso_date_opt},
    ids::{StayId, UserId},
    writes::invalid,
};

pub(super) const PURPOSE_MAX: usize = 200;
const REASON_MAX: usize = 500;
const AGE_MAX: i16 = 150;
/// An earlier year is a typing mistake, as in a birth date.
const FIRST_YEAR: i32 = 1900;

/// A Temporary Stay as the form sends it. Text is trimmed and an empty one is
/// `null`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StayInput {
    /// The client makes it up once per form, so that a repeated save makes one
    /// stay: the same id with the same content answers with what is there, with
    /// other content 409 `stale_write`.
    pub id: StayId,
    /// Opaque value; send back exactly as received. `null` for a new stay.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub updated_at: Option<OffsetDateTime>,
    /// 1 to 100 characters.
    pub name: String,
    pub sex: Sex,
    /// Of a NIK, a passport or another document: 5 to 20 letters and digits.
    /// Spaces are left out and letters become capitals. `null` when they have
    /// none to show.
    pub identity_number: Option<String>,
    /// At most 100 characters.
    pub birth_place: Option<String>,
    /// `YYYY-MM-DD`, not after the arrival. Exactly one of this and `age` is
    /// known.
    #[schema(format = Date)]
    pub birth_date: Option<String>,
    /// In full years as told on arrival, 0 to 150, when nobody knows the date.
    pub age: Option<i16>,
    /// In their own words, at most 100 characters. `null` for someone without
    /// one.
    pub occupation: Option<String>,
    pub nationality: Citizenship,
    /// Of a foreigner, who needs one, at most 100 characters; `null` for an
    /// Indonesian.
    pub country_of_origin: Option<String>,
    /// At most 200 characters.
    pub from: Option<String>,
    /// At most 200 characters.
    pub purpose: Option<String>,
    /// Whom they visit, who need not be a Resident: 1 to 100 characters.
    pub host_name: String,
    /// At most 200 characters.
    pub host_address: Option<String>,
    /// `YYYY-MM-DD`, not after today in the Village's time zone.
    #[serde(serialize_with = "iso_date", deserialize_with = "day")]
    #[schema(value_type = String, format = Date)]
    pub arrived_on: Date,
    /// As `arrived_on`, and not before it. `null` while they are here.
    #[serde(default, serialize_with = "iso_date_opt", deserialize_with = "day_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub left_on: Option<Date>,
    /// At most 500 characters.
    pub notes: Option<String>,
}

/// When someone left.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct EndStayInput {
    /// `YYYY-MM-DD`, not before the arrival and not after today in the Village's
    /// time zone.
    #[serde(deserialize_with = "day")]
    #[schema(value_type = String, format = Date)]
    pub left_on: Date,
}

/// Why a stay should never have been recorded.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct VoidStayInput {
    /// 1 to 500 characters. It may hold no NIK or family card number, and shows
    /// only with the stay.
    pub reason: String,
}

/// A Temporary Stay with the identity number masked (D-68).
#[derive(Debug, Serialize, ToSchema)]
pub struct StayDetail {
    pub id: StayId,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    pub name: String,
    pub sex: Sex,
    pub identity_number_masked: Option<String>,
    pub birth_place: Option<String>,
    /// Either this or `age` is known.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub birth_date: Option<Date>,
    /// As told on arrival.
    pub age: Option<i16>,
    pub occupation: Option<String>,
    pub nationality: Citizenship,
    pub country_of_origin: Option<String>,
    pub from: Option<String>,
    pub purpose: Option<String>,
    pub host_name: String,
    pub host_address: Option<String>,
    #[serde(serialize_with = "iso_date")]
    #[schema(value_type = String, format = Date)]
    pub arrived_on: Date,
    /// `null` while they are here.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub left_on: Option<Date>,
    pub notes: Option<String>,
    /// `null` while the stay stands.
    pub voided: Option<StayVoid>,
}

/// That a stay should never have been recorded.
#[derive(Debug, Serialize, ToSchema)]
pub struct StayVoid {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    pub reason: String,
}

/// The full identity number of one stay.
#[derive(Debug, Serialize, ToSchema)]
pub struct StayNumber {
    pub identity_number: Option<String>,
}

/// Which stays to find. What is left out asks for nothing, and everything else
/// has to be true at once.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StayFilter {
    /// Part of the name of who stays, at most 100 characters. No number finds them.
    pub text: Option<String>,
    /// The year they arrived in, from 1900 to this one.
    pub year: Option<i32>,
    /// Only those who have not left. A voided stay is none of them.
    pub still_here: bool,
}

/// A filter and the page of its answer, from 1.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StaySearch {
    pub filter: StayFilter,
    #[schema(minimum = 1)]
    pub page: Option<usize>,
}

/// 50 stays a page, voided ones included.
#[derive(Debug, Serialize, ToSchema)]
pub struct StayPage {
    /// On all pages.
    pub total: usize,
    pub stays: Vec<StayDetail>,
}

/// How recording a stay ended.
#[derive(Debug)]
pub enum RecordedStay {
    New(StayDetail),
    /// The same save arrived before; the stay as it is now.
    Repeated(StayDetail),
}

/// What is recorded of a stay. What the Audit Log keeps of a correction is this,
/// serialized, without the identity number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(super) struct Stay {
    pub(super) name: String,
    pub(super) sex: Sex,
    #[serde(skip)]
    pub(super) identity_number: Option<IdentityNumber>,
    pub(super) birth_place: Option<String>,
    #[serde(serialize_with = "iso_date_opt")]
    pub(super) birth_date: Option<Date>,
    pub(super) age: Option<i16>,
    pub(super) occupation: Option<String>,
    pub(super) nationality: Citizenship,
    pub(super) country_of_origin: Option<String>,
    pub(super) from: Option<String>,
    pub(super) purpose: Option<String>,
    pub(super) host_name: String,
    pub(super) host_address: Option<String>,
    #[serde(serialize_with = "iso_date")]
    pub(super) arrived_on: Date,
    #[serde(serialize_with = "iso_date_opt")]
    pub(super) left_on: Option<Date>,
    pub(super) notes: Option<String>,
}

/// A stay as stored.
struct StoredStay {
    id: StayId,
    updated_at: OffsetDateTime,
    stay: Stay,
    voided: Option<StayVoid>,
}

impl Stay {
    /// What changed, for the Audit Log.
    fn changes(&self, after: &Self) -> Vec<FieldChange> {
        let number = (self.identity_number != after.identity_number)
            .then(|| FieldChange::number("identity_number"));
        let rest = audit::diff(self, after)
            .into_iter()
            .map(|change| FieldChange::personal(&change.field, change.before, change.after));
        number.into_iter().chain(rest).collect()
    }
}

impl StoredStay {
    fn into_detail(self) -> StayDetail {
        let stay = self.stay;
        StayDetail {
            id: self.id,
            updated_at: self.updated_at,
            name: stay.name,
            sex: stay.sex,
            identity_number_masked: stay.identity_number.as_ref().map(IdentityNumber::masked),
            birth_place: stay.birth_place,
            birth_date: stay.birth_date,
            age: stay.age,
            occupation: stay.occupation,
            nationality: stay.nationality,
            country_of_origin: stay.country_of_origin,
            from: stay.from,
            purpose: stay.purpose,
            host_name: stay.host_name,
            host_address: stay.host_address,
            arrived_on: stay.arrived_on,
            left_on: stay.left_on,
            notes: stay.notes,
            voided: self.voided,
        }
    }
}

fn stay_not_found() -> ApiError {
    ApiError::NotFound("stay_not_found")
}

/// Check a form. What is wrong goes to `errors`, so that it can show every
/// mistake at once.
fn checked(input: StayInput, today: Date, errors: &mut Vec<FieldError>) -> Stay {
    let name = free_text("name", Some(input.name), NAME_MAX, errors);
    if name.is_none() {
        errors.push(invalid("name", "required"));
    }
    let host_name = free_text("host_name", Some(input.host_name), NAME_MAX, errors);
    if host_name.is_none() {
        errors.push(invalid("host_name", "required"));
    }
    let typed_number = present(input.identity_number.as_deref());
    let identity_number = typed_number.and_then(IdentityNumber::parse);
    if typed_number.is_some() && identity_number.is_none() {
        errors.push(invalid("identity_number", "identity_format"));
    }

    let typed_date = present(input.birth_date.as_deref());
    if typed_date.is_some() == input.age.is_some() {
        errors.push(invalid("birth_date", "birth_date_or_age"));
    }
    if input.age.is_some_and(|age| !(0..=AGE_MAX).contains(&age)) {
        errors.push(invalid("age", "invalid"));
    }
    let birth_date = typed_birth_date("birth_date", typed_date, today, errors);

    let country_of_origin = free_text(
        "country_of_origin",
        input.country_of_origin,
        NAME_MAX,
        errors,
    );
    match (input.nationality, &country_of_origin) {
        (Citizenship::Wna, None) => errors.push(invalid("country_of_origin", "required")),
        (Citizenship::Wni, Some(_)) => errors.push(invalid("country_of_origin", "invalid")),
        _ => {}
    }

    if input.arrived_on > today {
        errors.push(invalid("arrived_on", "date_in_future"));
    } else if input.arrived_on.year() < FIRST_YEAR {
        errors.push(invalid("arrived_on", "invalid"));
    } else if birth_date > Some(input.arrived_on) {
        errors.push(invalid("birth_date", "invalid"));
    }
    if let Some(left_on) = input.left_on {
        check_left_on(left_on, input.arrived_on, today, errors);
    }
    Stay {
        name: name.unwrap_or_default(),
        sex: input.sex,
        identity_number,
        birth_place: free_text("birth_place", input.birth_place, NAME_MAX, errors),
        birth_date,
        age: input.age,
        occupation: free_text("occupation", input.occupation, NAME_MAX, errors),
        nationality: input.nationality,
        country_of_origin,
        from: free_text("from", input.from, ADDRESS_MAX, errors),
        purpose: free_text("purpose", input.purpose, PURPOSE_MAX, errors),
        host_name: host_name.unwrap_or_default(),
        host_address: free_text("host_address", input.host_address, ADDRESS_MAX, errors),
        arrived_on: input.arrived_on,
        left_on: input.left_on,
        notes: free_text("notes", input.notes, NOTES_MAX, errors),
    }
}

fn check_left_on(left_on: Date, arrived_on: Date, today: Date, errors: &mut Vec<FieldError>) {
    if left_on > today {
        errors.push(invalid("left_on", "date_in_future"));
    } else if left_on < arrived_on {
        errors.push(invalid("left_on", "left_before_arrival"));
    }
}

/// The first and the last day of a year that someone can have arrived in.
///
/// # Errors
/// 422 `validation_failed` (`year`, `invalid`).
pub(super) fn days_of(year: i32, today: Date) -> Result<(Date, Date), ApiError> {
    let day = |month, day| Date::from_calendar_date(year, month, day).ok();
    (FIRST_YEAR..=today.year())
        .contains(&year)
        .then(|| day(Month::January, 1).zip(day(Month::December, 31)))
        .flatten()
        .ok_or_else(|| ApiError::Validation(vec![invalid("year", "invalid")]))
}

/// Record a stay, once.
///
/// # Errors
/// 422 `validation_failed`; 409 `stale_write` when other content was saved
/// under the same id; 403 `resident_data_mode_mismatch`.
pub async fn create(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    clock: Now,
    input: StayInput,
) -> Result<RecordedStay, ApiError> {
    let id = input.id;
    let digest = digest(&input)?;
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_any(&mut tx, mode).await?;
    if let Some(stay) = repeated(&mut tx, id, &digest).await? {
        return Ok(RecordedStay::Repeated(stay));
    }
    let mut errors = Vec::new();
    let stay = checked(input, clock.today, &mut errors);
    valid(errors)?;
    // This waits for the same save when it is still running.
    let inserted = sqlx::query_scalar!(
        "INSERT INTO temporary_stays
             (id, name, sex, identity_number, birth_place, birth_date, age, occupation,
              nationality, country_of_origin, came_from, purpose, host_name, host_address,
              arrived_on, left_on, notes, digest, recorded_at, recorded_by)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18,
                 $19, $20)
         ON CONFLICT (id) DO NOTHING RETURNING id",
        id.0,
        stay.name,
        stay.sex.as_str(),
        stay.identity_number.as_ref().map(IdentityNumber::as_str),
        stay.birth_place,
        stay.birth_date,
        stay.age,
        stay.occupation,
        stay.nationality.as_str(),
        stay.country_of_origin,
        stay.from,
        stay.purpose,
        stay.host_name,
        stay.host_address,
        stay.arrived_on,
        stay.left_on,
        stay.notes,
        digest,
        clock.at,
        actor.0,
    )
    .fetch_optional(&mut *tx)
    .await
    .context("saving the stay")?;
    if inserted.is_none() {
        let stay = repeated(&mut tx, id, &digest).await?;
        let stay = stay.context("a stay that was in the way is gone")?;
        return Ok(RecordedStay::Repeated(stay));
    }
    let (action, summary) = (AuditAction::Create, RECORDED_STAY);
    record(&mut tx, actor, action, id, summary, Vec::new()).await?;
    let saved = one(&mut tx, id).await?;
    tx.commit().await.context("committing the stay")?;
    Ok(RecordedStay::New(saved.into_detail()))
}

/// The stay that an earlier save with this id made.
///
/// # Errors
/// 409 `stale_write` when that had other content.
async fn repeated(
    conn: &mut PgConnection,
    id: StayId,
    digest: &[u8],
) -> Result<Option<StayDetail>, ApiError> {
    let stored = sqlx::query_scalar!("SELECT digest FROM temporary_stays WHERE id = $1", id.0)
        .fetch_optional(&mut *conn)
        .await
        .context("looking for the same save")?;
    match stored {
        None => Ok(None),
        Some(stored) if stored == digest => Ok(Some(one(conn, id).await?.into_detail())),
        Some(_) => Err(ApiError::Conflict("stale_write")),
    }
}

/// Replace a stay with what the form holds, its departure included. A form that
/// changes nothing leaves no trace.
///
/// # Errors
/// 404 `stay_not_found`; 409 `already_voided`, or `stale_write` when
/// `updated_at` is not the stored one; 422 `validation_failed`; 403
/// `resident_data_mode_mismatch`.
pub async fn update(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    today: Date,
    id: StayId,
    input: StayInput,
) -> Result<StayDetail, ApiError> {
    let updated_at = input.updated_at;
    let mut errors = Vec::new();
    if input.id != id {
        errors.push(invalid("id", "invalid"));
    }
    if updated_at.is_none() {
        errors.push(invalid("updated_at", "required"));
    }
    let stay = checked(input, today, &mut errors);

    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_any(&mut tx, mode).await?;
    let before = standing(&mut tx, id).await?;
    if updated_at.is_some_and(|updated_at| updated_at != before.updated_at) {
        return Err(ApiError::Conflict("stale_write"));
    }
    valid(errors)?;
    let changes = before.stay.changes(&stay);
    if changes.is_empty() {
        return Ok(before.into_detail());
    }
    sqlx::query!(
        "UPDATE temporary_stays
         SET name = $2, sex = $3, identity_number = $4, birth_place = $5, birth_date = $6,
             age = $7, occupation = $8, nationality = $9, country_of_origin = $10,
             came_from = $11, purpose = $12, host_name = $13, host_address = $14,
             arrived_on = $15, left_on = $16, notes = $17, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        stay.name,
        stay.sex.as_str(),
        stay.identity_number.as_ref().map(IdentityNumber::as_str),
        stay.birth_place,
        stay.birth_date,
        stay.age,
        stay.occupation,
        stay.nationality.as_str(),
        stay.country_of_origin,
        stay.from,
        stay.purpose,
        stay.host_name,
        stay.host_address,
        stay.arrived_on,
        stay.left_on,
        stay.notes,
    )
    .execute(&mut *tx)
    .await
    .context("correcting the stay")?;
    let (action, summary) = (AuditAction::Update, CORRECTED_STAY);
    record(&mut tx, actor, action, id, summary, changes).await?;
    let saved = one(&mut tx, id).await?;
    tx.commit().await.context("committing the correction")?;
    Ok(saved.into_detail())
}

/// Record that someone left. Another date is a correction, see [`update`].
///
/// # Errors
/// 404 `stay_not_found`; 409 `already_voided` or `stay_ended`; 422
/// `validation_failed`; 403 `resident_data_mode_mismatch`.
pub async fn end(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    today: Date,
    id: StayId,
    input: &EndStayInput,
) -> Result<StayDetail, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_any(&mut tx, mode).await?;
    let before = standing(&mut tx, id).await?;
    if before.stay.left_on.is_some() {
        return Err(ApiError::Conflict("stay_ended"));
    }
    let mut errors = Vec::new();
    check_left_on(input.left_on, before.stay.arrived_on, today, &mut errors);
    valid(errors)?;
    sqlx::query!(
        "UPDATE temporary_stays SET left_on = $2, updated_at = clock_timestamp() WHERE id = $1",
        id.0,
        input.left_on,
    )
    .execute(&mut *tx)
    .await
    .context("ending the stay")?;
    let left_on = Value::from(input.left_on.to_string());
    let changes = vec![FieldChange::personal("left_on", Value::Null, left_on)];
    let (action, summary) = (AuditAction::Update, ENDED_STAY);
    record(&mut tx, actor, action, id, summary, changes).await?;
    let saved = one(&mut tx, id).await?;
    tx.commit().await.context("committing the departure")?;
    Ok(saved.into_detail())
}

/// Void a stay that should never have been recorded. It is kept, and is in no
/// register.
///
/// # Errors
/// 404 `stay_not_found`; 409 `already_voided`; 422 `validation_failed`; 403
/// `resident_data_mode_mismatch`.
pub async fn void(
    db: &PgPool,
    mode: Mode,
    actor: UserId,
    now: OffsetDateTime,
    id: StayId,
    input: VoidStayInput,
) -> Result<StayDetail, ApiError> {
    let mut errors = Vec::new();
    let reason = free_text("reason", Some(input.reason), REASON_MAX, &mut errors);
    if reason.is_none() {
        errors.push(invalid("reason", "required"));
    }
    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_any(&mut tx, mode).await?;
    standing(&mut tx, id).await?;
    valid(errors)?;
    sqlx::query!(
        "UPDATE temporary_stays
         SET voided_at = $2, voided_by = $3, void_reason = $4, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        now,
        actor.0,
        reason,
    )
    .execute(&mut *tx)
    .await
    .context("voiding the stay")?;
    // The entry does not tell the reason, which may name someone.
    let (action, summary) = (AuditAction::Update, VOIDED_STAY);
    record(&mut tx, actor, action, id, summary, Vec::new()).await?;
    let saved = one(&mut tx, id).await?;
    tx.commit().await.context("committing the void")?;
    Ok(saved.into_detail())
}

/// One stay, the identity number masked.
///
/// # Errors
/// 404 `stay_not_found`.
pub async fn get(db: &PgPool, id: StayId) -> Result<StayDetail, ApiError> {
    let mut conn = db.acquire().await.context("connecting")?;
    Ok(one(&mut conn, id).await?.into_detail())
}

/// The full identity number of one stay. It leaves an Audit Entry.
///
/// # Errors
/// 404 `stay_not_found`.
pub async fn reveal(db: &PgPool, actor: UserId, id: StayId) -> Result<StayNumber, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let number = one(&mut tx, id).await?.stay.identity_number;
    let (action, summary) = (AuditAction::Reveal, REVEALED_STAY);
    record(&mut tx, actor, action, id, summary, Vec::new()).await?;
    tx.commit().await.context("committing the reveal")?;
    Ok(StayNumber {
        identity_number: number.map(|number| number.as_str().to_owned()),
    })
}

/// The stays that match a filter: best match first when it has a name, then the
/// latest arrival.
///
/// # Errors
/// 422 `validation_failed` (`text`/`text_too_long`, `year` or `page`/`invalid`).
pub async fn search(db: &PgPool, today: Date, input: &StaySearch) -> Result<StayPage, ApiError> {
    let filter = &input.filter;
    valid(check_text(filter.text.as_deref()).into_iter().collect())?;
    let days = filter.year.map(|year| days_of(year, today)).transpose()?;
    let mut tx = snapshot(db).await?;
    prepare(&mut tx).await?;
    // A name matches as in `search_residents.sql`.
    let found = sqlx::query_scalar!(
        r"SELECT id FROM temporary_stays
          WHERE ($1::text IS NULL
                 OR pranata_unaccent(lower(name)) %> pranata_unaccent(lower($1))
                 OR pranata_unaccent(lower(name)) LIKE
                    '%' || regexp_replace(pranata_unaccent(lower($1)), '([\\%_])', '\\\1', 'g')
                        || '%')
            AND ($2::date IS NULL OR arrived_on BETWEEN $2 AND $3)
            AND (NOT $4::boolean OR (left_on IS NULL AND voided_at IS NULL))
          ORDER BY word_similarity(pranata_unaccent(lower($1)), pranata_unaccent(lower(name))) DESC,
                   arrived_on DESC, seq DESC",
        cleaned(filter.text.as_deref()),
        days.map(|(first, _)| first),
        days.map(|(_, last)| last),
        filter.still_here,
    )
    .fetch_all(&mut *tx)
    .await
    .context("searching the stays")?;
    let stays = read(&mut tx, on_page(&found, input.page)?).await?;
    Ok(StayPage {
        total: found.len(),
        stays: stays.into_iter().map(StoredStay::into_detail).collect(),
    })
}

/// The stays of the register from `first` to `last`: everyone who arrived then,
/// in that order, but the voided ones. With their ids, in the same order.
pub(super) async fn arrived_between(
    conn: &mut PgConnection,
    (first, last): (Date, Date),
) -> anyhow::Result<(Vec<Uuid>, Vec<Stay>)> {
    let ids = sqlx::query_scalar!(
        "SELECT id FROM temporary_stays
         WHERE arrived_on BETWEEN $1 AND $2 AND voided_at IS NULL
         ORDER BY arrived_on, seq",
        first,
        last,
    )
    .fetch_all(&mut *conn)
    .await
    .context("reading which stays the register has")?;
    let stays = read(conn, &ids).await?;
    Ok((ids, stays.into_iter().map(|stored| stored.stay).collect()))
}

/// `stays` in the order given.
async fn read(conn: &mut PgConnection, stays: &[Uuid]) -> anyhow::Result<Vec<StoredStay>> {
    let rows = sqlx::query!(
        "SELECT id, name, sex, identity_number, birth_place, birth_date, age, occupation,
                nationality, country_of_origin, came_from, purpose, host_name, host_address,
                arrived_on, left_on, notes, updated_at, voided_at, void_reason
         FROM temporary_stays WHERE id = ANY($1) ORDER BY array_position($1, id)",
        stays
    )
    .fetch_all(conn)
    .await
    .context("reading the stays")?;
    rows.into_iter()
        .map(|row| {
            let nationality = Citizenship::from_word(&row.nationality);
            Ok(StoredStay {
                id: StayId(row.id),
                updated_at: row.updated_at,
                stay: Stay {
                    name: row.name,
                    sex: Sex::from_word(&row.sex).context("unknown stored sex")?,
                    identity_number: row
                        .identity_number
                        .as_deref()
                        .and_then(IdentityNumber::parse),
                    birth_place: row.birth_place,
                    birth_date: row.birth_date,
                    age: row.age,
                    occupation: row.occupation,
                    nationality: nationality.context("unknown stored nationality")?,
                    country_of_origin: row.country_of_origin,
                    from: row.came_from,
                    purpose: row.purpose,
                    host_name: row.host_name,
                    host_address: row.host_address,
                    arrived_on: row.arrived_on,
                    left_on: row.left_on,
                    notes: row.notes,
                },
                voided: row
                    .voided_at
                    .zip(row.void_reason)
                    .map(|(at, reason)| StayVoid { at, reason }),
            })
        })
        .collect()
}

async fn one(conn: &mut PgConnection, id: StayId) -> Result<StoredStay, ApiError> {
    read(conn, &[id.0]).await?.pop().ok_or_else(stay_not_found)
}

/// A stay that is about to change, locked.
///
/// # Errors
/// 404 `stay_not_found`; 409 `already_voided`.
async fn standing(conn: &mut PgConnection, id: StayId) -> Result<StoredStay, ApiError> {
    sqlx::query!(
        "SELECT id FROM temporary_stays WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("locking the stay")?;
    let stored = one(conn, id).await?;
    if stored.voided.is_some() {
        return Err(ApiError::Conflict("already_voided"));
    }
    Ok(stored)
}

/// Append an entry about a stay. Who stays is no Resident, so it is in nobody's
/// history, and the summary never says whose it is (D-69).
async fn record(
    conn: &mut PgConnection,
    actor: UserId,
    action: AuditAction,
    id: StayId,
    summary: Summary,
    changes: Vec<FieldChange>,
) -> Result<(), ApiError> {
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action,
            object_type: "temporary_stay",
            object_id: id.0.to_string(),
            summary: summary.text().to_owned(),
            changes,
            residents: &[],
        },
    )
    .await?;
    Ok(())
}
