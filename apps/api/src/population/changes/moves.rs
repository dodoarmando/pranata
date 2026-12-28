//! An Internal Move: Families go to another RT of the Village, because they moved
//! or because the region tree changed. Their people go along.

use crate::population::summaries::{MOVE, Summary};
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::Date;
use utoipa::ToSchema;

use super::{
    ChangeHeader, Dated, FamilyAsRead, FamilyStep, Now, Plan, Recorded, Step, about_families,
    lock_all_as_read, record,
};
use crate::{
    ApiError,
    ids::{FamilyId, RegionUnitId, UserId},
    population::{
        access::Mode,
        families::{
            FamilyFields, StoredMember,
            check::{ADDRESS_MAX, check_rt, free_text, valid},
        },
        recap::ChangeKind,
    },
    writes::invalid,
};

/// How many Families move at once.
const FAMILIES_MAX: usize = 100;

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct MoveInput {
    pub header: ChangeHeader,
    /// All of them move, or none. Someone has to live in each.
    #[schema(min_items = 1, max_items = 100)]
    pub families: Vec<FamilyAsRead>,
    /// The RT they go to; none of them may be there already.
    #[schema(value_type = uuid::Uuid)]
    pub rt_id: RegionUnitId,
    /// Their new address, at most 200 characters; only for one Family. `null`
    /// keeps what is recorded.
    pub address: Option<String>,
}

/// Record that Families moved to another RT.
///
/// # Errors
/// As every change: 409 `population_not_locked` or `stale_write`, about the
/// Families that changed since; 422 `event_date_future` or
/// `event_date_too_early`; 403 `resident_data_mode_mismatch`. Also 404
/// `family_not_found`; 422 `same_rt`, about those that are there already, or
/// `validation_failed`.
pub async fn record_move(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: MoveInput,
    clock: Now,
) -> Result<Recorded, ApiError> {
    record(db, actor, mode, input, clock).await
}

impl Dated for MoveInput {
    const KIND: ChangeKind = ChangeKind::Move;
    const SUMMARY: Summary = MOVE;

    fn header(&self) -> &ChangeHeader {
        &self.header
    }

    async fn plan(self, conn: &mut PgConnection, _today: Date) -> Result<Plan, ApiError> {
        let mut errors = Vec::new();
        let ids: HashSet<FamilyId> = self.families.iter().map(|one| one.family).collect();
        if ids.is_empty() {
            errors.push(invalid("families", "required"));
        } else if self.families.len() > FAMILIES_MAX {
            errors.push(invalid("families", "too_many_items"));
        } else if ids.len() < self.families.len() {
            errors.push(invalid("families", "invalid"));
        }
        let address = free_text("address", self.address, ADDRESS_MAX, &mut errors);
        if address.is_some() && self.families.len() > 1 {
            errors.push(invalid("address", "invalid"));
        }
        check_rt(conn, self.rt_id, &mut errors).await?;
        valid(errors)?;

        let families = lock_all_as_read(conn, &self.families).await?;
        if !families
            .iter()
            .all(|family| family.members.iter().any(StoredMember::is_active))
        {
            return Err(ApiError::Validation(vec![invalid("families", "invalid")]));
        }
        let there: Vec<FamilyId> = families
            .iter()
            .filter(|family| family.card.rt_id == self.rt_id)
            .map(|family| family.id)
            .collect();
        if !there.is_empty() {
            return Err(about_families(ApiError::Unprocessable("same_rt"), there));
        }
        let people = families
            .iter()
            .flat_map(|family| {
                let members = family.members.iter().filter(|member| member.is_active());
                members.map(|member| Step::on_card(family.id, member))
            })
            .collect();
        let families = families
            .into_iter()
            .map(|family| FamilyStep {
                id: family.id,
                after: FamilyFields {
                    rt_id: self.rt_id,
                    card_number: family.card.card_number.clone(),
                    address: address.clone().or_else(|| family.card.address.clone()),
                },
                before: Some(family.card),
                writes_address: address.is_some(),
            })
            .collect();
        Ok(Plan {
            place: None,
            people,
            families,
        })
    }
}
