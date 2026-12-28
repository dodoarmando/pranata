//! A Departure: a whole Family or some of its members move out of the Village,
//! and stay recorded.

use crate::population::summaries::{DEPARTURE, Summary};
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;

use super::{
    ChangeHeader, Dated, NewHead, Now, PLACE_MAX, Plan, Recorded, leave, lock_as_read, record,
};
use crate::{
    ApiError,
    ids::{FamilyId, ResidentId, UserId},
    population::{
        access::Mode,
        families::{
            ResidentState,
            check::{free_text, valid},
        },
        recap::ChangeKind,
    },
    writes::invalid,
};

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DepartureInput {
    pub header: ChangeHeader,
    /// Where they went, at most 200 characters.
    pub to: Option<String>,
    pub family: FamilyId,
    /// `updated_at` of the Family, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// Those of its active members who go, all or some.
    #[schema(min_items = 1)]
    pub residents: Vec<ResidentId>,
    /// Only when the head goes and others stay.
    pub new_head: Option<NewHead>,
}

/// Record that people moved out of the Village.
///
/// # Errors
/// As every change: 409 `population_not_locked` or `stale_write`; 422
/// `event_date_future` or `event_date_too_early`; 403
/// `resident_data_mode_mismatch`. Also 404 `family_not_found`; 422
/// `new_head_needed` or `validation_failed`.
pub async fn record_departure(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: DepartureInput,
    clock: Now,
) -> Result<Recorded, ApiError> {
    record(db, actor, mode, input, clock).await
}

impl Dated for DepartureInput {
    const KIND: ChangeKind = ChangeKind::Departure;
    const SUMMARY: Summary = DEPARTURE;

    fn header(&self) -> &ChangeHeader {
        &self.header
    }

    async fn plan(self, conn: &mut PgConnection, _today: Date) -> Result<Plan, ApiError> {
        let mut errors = Vec::new();
        let place = free_text("to", self.to, PLACE_MAX, &mut errors);
        let family = lock_as_read(conn, self.family, self.updated_at).await?;
        let active: HashSet<ResidentId> = family
            .members
            .iter()
            .filter(|member| member.is_active())
            .map(|member| member.id)
            .collect();
        let going: HashSet<ResidentId> = self.residents.iter().copied().collect();
        if going.is_empty() {
            errors.push(invalid("residents", "required"));
        } else if going.len() < self.residents.len() || !going.is_subset(&active) {
            errors.push(invalid("residents", "invalid"));
        }
        let people = leave(
            &family,
            &self.residents,
            (ResidentState::Left, self.header.happened_on),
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
