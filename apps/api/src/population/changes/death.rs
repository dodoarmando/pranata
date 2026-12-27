//! A Death: someone is no longer in the Village, and stays recorded.

use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;

use super::{
    ChangeHeader, Dated, NewHead, Now, PLACE_MAX, Plan, Recorded, leave, lock_as_read, record,
};
use crate::{
    ApiError,
    ids::{ResidentId, UserId},
    population::{
        access::Mode,
        families::{
            ResidentState,
            check::{free_text, valid},
            family_of,
        },
        recap::ChangeKind,
    },
    writes::invalid,
};

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeathInput {
    pub header: ChangeHeader,
    pub resident: ResidentId,
    /// `updated_at` of their Family, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// Where they died, at most 200 characters.
    pub place: Option<String>,
    /// Only when they are the head of others who stay.
    pub new_head: Option<NewHead>,
}

/// Record that someone died.
///
/// # Errors
/// As every change: 409 `population_not_locked` or `stale_write`; 422
/// `event_date_future` or `event_date_too_early`; 403
/// `resident_data_mode_mismatch`. Also 404 `resident_not_found`; 409
/// `resident_not_active`; 422 `new_head_needed` or `validation_failed`.
pub async fn record_death(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: DeathInput,
    clock: Now,
) -> Result<Recorded, ApiError> {
    record(db, actor, mode, input, clock).await
}

impl Dated for DeathInput {
    const KIND: ChangeKind = ChangeKind::Death;
    const SUMMARY: &'static str = "Recorded a death";

    fn header(&self) -> &ChangeHeader {
        &self.header
    }

    async fn plan(self, conn: &mut PgConnection, _today: Date) -> Result<Plan, ApiError> {
        let mut errors = Vec::new();
        let place = free_text("place", self.place, PLACE_MAX, &mut errors);
        let family = family_of(conn, self.resident).await?;
        let family = lock_as_read(conn, family, self.updated_at).await?;
        let member = family
            .members
            .iter()
            .find(|member| member.id == self.resident && member.is_active())
            .ok_or(ApiError::Conflict("resident_not_active"))?;
        if member.person.birth_date > Some(self.header.happened_on) {
            errors.push(invalid("header.happened_on", "invalid"));
        }
        let people = leave(
            &family,
            &[self.resident],
            ResidentState::Died,
            self.new_head.as_ref(),
            &mut errors,
        )?;
        valid(errors)?;
        Ok(Plan {
            place,
            people,
            families: Vec::new(),
        })
    }
}
