//! A Birth: a newborn joins a Family.

use crate::population::summaries::{BIRTH, Summary};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime, format_description::well_known::Iso8601};
use utoipa::ToSchema;

use super::{ChangeHeader, Dated, Now, Plan, Recorded, enter, lock_as_read, record, used_again};
use crate::{
    ApiError,
    ids::{FamilyId, UserId},
    population::{
        access::Mode,
        families::{
            MemberInput,
            check::{
                NikHolder, check_elsewhere, check_entry, check_known, check_niks, check_rt_of,
                checked_member, nik_holders, present, valid,
            },
            store::free_place,
        },
        recap::ChangeKind,
    },
    writes::invalid,
};

/// The name of a child who has none yet.
const UNNAMED: &str = "Belum bernama";

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct BirthInput {
    pub header: ChangeHeader,
    pub family: FamilyId,
    /// `updated_at` of the Family, exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// Without a name they are recorded as "Belum bernama". The birth date is
    /// the date of the event, so it is `null` or the same. The citizenship has
    /// to be known.
    pub child: MemberInput,
}

/// Record a birth.
///
/// # Errors
/// As every change: 409 `population_not_locked` or `stale_write`; 422
/// `event_date_future` or `event_date_too_early`; 403
/// `resident_data_mode_mismatch`. Also 404 `family_not_found`; 422
/// `validation_failed`, whose fields of the child are `child.…`.
pub async fn record_birth(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: BirthInput,
    clock: Now,
) -> Result<Recorded, ApiError> {
    record(db, actor, mode, input, clock)
        .await
        .map_err(of_the_child)
}

/// The checks know the child as the only member of a form.
fn of_the_child(error: ApiError) -> ApiError {
    match error {
        ApiError::Validation(mut errors) => {
            for error in &mut errors {
                if let Some(field) = error.field.strip_prefix("members.0.") {
                    error.field = format!("child.{field}");
                }
            }
            ApiError::Validation(errors)
        }
        other => other,
    }
}

impl Dated for BirthInput {
    const KIND: ChangeKind = ChangeKind::Birth;
    const SUMMARY: Summary = BIRTH;

    fn header(&self) -> &ChangeHeader {
        &self.header
    }

    async fn plan(self, conn: &mut PgConnection, today: Date) -> Result<Plan, ApiError> {
        let mut errors = Vec::new();
        let mut child = self.child;
        if present(Some(&child.name)).is_none() {
            UNNAMED.clone_into(&mut child.name);
        }
        let born = self.header.happened_on.format(&Iso8601::DATE).ok();
        if let Some(typed) = present(child.birth_date.as_deref())
            && Some(typed) != born.as_deref()
        {
            errors.push(invalid("child.birth_date", "invalid"));
        }
        child.birth_date = born;
        check_known(std::slice::from_ref(&child), &mut errors);
        let children = vec![checked_member(0, child, today, &mut errors)];

        check_rt_of(conn, self.family, &mut errors).await?;
        let family = lock_as_read(conn, self.family, self.updated_at).await?;
        check_entry(&family.members, &children, &mut errors);
        check_niks(family.card.card_number.as_ref(), &children, &mut errors);
        check_elsewhere(conn, None, &children, &mut errors).await?;
        // Nobody who is recorded is born again.
        let holders = nik_holders(conn, &children).await?;
        errors.extend(holders.iter().map(NikHolder::refused));
        valid(errors)?;
        let free = free_place(conn, family.id).await?;
        Ok(Plan {
            place: None,
            people: enter(family.id, free, children, &[].into()),
            families: used_again(&family).into_iter().collect(),
        })
    }
}
