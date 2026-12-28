//! An Arrival: people move into the Village, as a new Family or into one that
//! is there. Who once lived here gets their record back, and so does a Family
//! that nobody lives in any more.

use crate::population::summaries::{ARRIVAL, Summary};
use std::collections::HashMap;

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ChangeHeader, Dated, FamilyStep, Now, PLACE_MAX, Plan, Recorded, enter, record, used_again,
};
use crate::{
    ApiError, FieldError,
    error::ProblemAbout,
    ids::{ChangeId, FamilyId, ResidentId, UserId},
    population::{
        access::Mode,
        families::{
            FamilyFields, FamilyInput, Member, MemberInput, ResidentState, StoredFamily,
            StoredMember,
            check::{
                NikHolder, card_holder, check_born, check_born_first, check_elsewhere, check_entry,
                check_known, check_niks, check_rt, check_rt_of, checked, checked_member, free_text,
                nik_holders, valid,
            },
            family_not_found,
            store::{free_place, lock_all, read},
        },
        recap::ChangeKind,
    },
    writes::invalid,
};

/// The Family that people arrive in.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ArrivalFamily {
    /// A new one. When its card number is that of a Family nobody lives in any
    /// more, that one is used again, with this RT and address.
    New(FamilyInput),
    /// One that is there.
    Join {
        family: FamilyId,
        /// `updated_at` of the Family, exactly as received.
        #[serde(with = "time::serde::rfc3339")]
        #[schema(value_type = String, format = DateTime)]
        updated_at: OffsetDateTime,
        /// Only those who arrive.
        members: Vec<MemberInput>,
    },
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ArrivalInput {
    pub header: ChangeHeader,
    /// Where they came from, at most 200 characters.
    pub from: Option<String>,
    /// The birth date and citizenship of everyone who arrives have to be known.
    pub family: ArrivalFamily,
    /// Those the form found by their NIK as someone who once left. Their record
    /// is used again, with what the form says about them.
    #[serde(default)]
    pub returning: Vec<ResidentId>,
}

/// Record that people moved into the Village.
///
/// # Errors
/// As every change: 409 `population_not_locked` or `stale_write`; 422
/// `event_date_future` or `event_date_too_early`; 403
/// `resident_data_mode_mismatch`. Also 404 `family_not_found`; 409 `nik_left`,
/// about those who left and are not in `returning`, or `nik_of_dead`, about the
/// Death that has to be voided first; 422 `validation_failed`.
pub async fn record_arrival(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: ArrivalInput,
    clock: Now,
) -> Result<Recorded, ApiError> {
    record(db, actor, mode, input, clock).await
}

impl Dated for ArrivalInput {
    const KIND: ChangeKind = ChangeKind::Arrival;
    const SUMMARY: Summary = ARRIVAL;

    fn header(&self) -> &ChangeHeader {
        &self.header
    }

    async fn plan(self, conn: &mut PgConnection, today: Date) -> Result<Plan, ApiError> {
        let mut errors = Vec::new();
        let place = free_text("from", self.from, PLACE_MAX, &mut errors);
        let (target, mut members) = read_form(self.family, today, &mut errors);
        check_born(&members, self.header.happened_on, &mut errors);
        let id = match &target {
            Target::New(id, card) => {
                check_rt(conn, card.rt_id, &mut errors).await?;
                let holder = match &card.card_number {
                    Some(number) => card_holder(conn, number).await?,
                    None => None,
                };
                holder.unwrap_or(*id)
            }
            Target::Join(id, _) => {
                check_rt_of(conn, *id, &mut errors).await?;
                *id
            }
        };
        let holders = nik_holders(conn, &members).await?;
        // Also the Families that people return from: their cards change too.
        let mut families: Vec<FamilyId> = holders.iter().map(|holder| holder.family).collect();
        families.push(id);
        lock_all(conn, &families).await?;
        let (stored, family) = arrive_in(target, read(conn, id).await?, &members, &mut errors)?;

        let returning = returning(conn, &holders, &self.returning, &mut errors).await?;
        let back = holders
            .iter()
            .filter(|holder| returning.contains_key(&holder.resident));
        // The form may have made up an id for someone it did not know yet.
        for holder in back.clone() {
            members[holder.index].id = None;
        }
        check_elsewhere(conn, None, &members, &mut errors).await?;
        for holder in back {
            members[holder.index].id = Some(holder.resident);
        }
        let back: Vec<Uuid> = returning.keys().map(|resident| resident.0).collect();
        check_born_first(conn, &back, &members, &mut errors).await?;
        check_entry(&stored, &members, &mut errors);
        valid(errors)?;
        refuse_known(conn, &holders, &returning).await?;
        let free = free_place(conn, id).await?;
        Ok(Plan {
            place,
            people: enter(id, free, members, &returning),
            families: family.into_iter().collect(),
        })
    }
}

/// Where the form lets people arrive, once it is read.
enum Target {
    /// Under this id, unless the card number is that of an emptied Family.
    New(FamilyId, FamilyFields),
    Join(FamilyId, OffsetDateTime),
}

/// Check what needs no row of the database.
fn read_form(
    family: ArrivalFamily,
    today: Date,
    errors: &mut Vec<FieldError>,
) -> (Target, Vec<Member>) {
    match family {
        ArrivalFamily::New(input) => {
            check_known(&input.members, errors);
            let id = input.id;
            let (card, members) = checked(input, today, errors);
            (Target::New(id, card), members)
        }
        ArrivalFamily::Join {
            family,
            updated_at,
            members,
        } => {
            check_known(&members, errors);
            let members = members
                .into_iter()
                .enumerate()
                .map(|(index, member)| checked_member(index, member, today, errors))
                .collect();
            (Target::Join(family, updated_at), members)
        }
    }
}

/// Whether people can arrive in the Family that `target` led to, which is
/// `stored` unless it is new. The answer is who is on its card already, and
/// what becomes of the Family itself.
///
/// # Errors
/// 404 `family_not_found`; 409 `stale_write`, also when another form made a
/// Family under the id of this one.
fn arrive_in(
    target: Target,
    stored: Option<StoredFamily>,
    members: &[Member],
    errors: &mut Vec<FieldError>,
) -> Result<(Vec<StoredMember>, Option<FamilyStep>), ApiError> {
    match (target, stored) {
        (Target::New(id, after), None) => {
            let new = FamilyStep {
                id,
                before: None,
                after,
                writes_address: true,
            };
            Ok((Vec::new(), Some(new)))
        }
        (Target::New(_, card), Some(stored)) => {
            if card.card_number.is_none() || card.card_number != stored.card.card_number {
                return Err(ApiError::Conflict("stale_write"));
            }
            if stored.members.iter().any(StoredMember::is_active) {
                errors.push(invalid("card_number", "card_number_taken"));
                return Ok((Vec::new(), None));
            }
            let again = FamilyStep {
                id: stored.id,
                before: Some(stored.card),
                after: card,
                writes_address: true,
            };
            Ok((stored.members, Some(again)))
        }
        (Target::Join(..), None) => Err(family_not_found()),
        (Target::Join(_, updated_at), Some(stored)) => {
            if stored.updated_at != updated_at {
                return Err(ApiError::Conflict("stale_write"));
            }
            check_niks(stored.card.card_number.as_ref(), members, errors);
            let again = used_again(&stored);
            Ok((stored.members, again))
        }
    }
}

/// Those who left and whom the User `asked` to bring back, as they are recorded
/// and with the Family they are in.
async fn returning(
    conn: &mut PgConnection,
    holders: &[NikHolder],
    asked: &[ResidentId],
    errors: &mut Vec<FieldError>,
) -> Result<HashMap<ResidentId, (FamilyId, StoredMember)>, ApiError> {
    if asked
        .iter()
        .any(|id| holders.iter().all(|holder| holder.resident != *id))
    {
        errors.push(invalid("returning", "invalid"));
    }
    let mut returning = HashMap::new();
    for holder in holders {
        if holder.state == ResidentState::Left && asked.contains(&holder.resident) {
            let family = read(conn, holder.family).await?;
            let members = family.into_iter().flat_map(|family| family.members);
            returning.extend(
                members
                    .filter(|member| member.id == holder.resident)
                    .map(|member| (member.id, (holder.family, member))),
            );
        }
        if holder.state == ResidentState::Active {
            errors.push(holder.refused());
        }
    }
    Ok(returning)
}

/// Whoever is recorded already and does not return was not known to the User:
/// the dead do not arrive, and who left is asked about first.
///
/// # Errors
/// 409 `nik_of_dead`, about their Death; 409 `nik_left`, about everyone it is
/// true of.
async fn refuse_known(
    conn: &mut PgConnection,
    holders: &[NikHolder],
    returning: &HashMap<ResidentId, (FamilyId, StoredMember)>,
) -> Result<(), ApiError> {
    if let Some(dead) = holders.iter().find(|h| h.state == ResidentState::Died) {
        let death = sqlx::query!(
            "SELECT c.id, c.happened_on
             FROM population_changes c
             JOIN population_change_residents r ON r.change_id = c.id
             WHERE r.resident_id = $1 AND c.kind = $2 AND r.state_after = $3
               AND c.voided_at IS NULL
             ORDER BY c.seq DESC LIMIT 1",
            dead.resident.0,
            ChangeKind::Death.as_str(),
            ResidentState::Died.as_str(),
        )
        .fetch_optional(conn)
        .await
        .context("looking for the death")?;
        return Err(ApiError::Conflict("nik_of_dead").about(ProblemAbout {
            change_id: death.as_ref().map(|death| ChangeId(death.id)),
            date: death.map(|death| death.happened_on),
            resident_ids: vec![dead.resident],
            ..ProblemAbout::default()
        }));
    }
    let left: Vec<ResidentId> = holders
        .iter()
        .map(|holder| holder.resident)
        .filter(|id| !returning.contains_key(id))
        .collect();
    if left.is_empty() {
        Ok(())
    } else {
        Err(ApiError::Conflict("nik_left").about(ProblemAbout {
            resident_ids: left,
            ..ProblemAbout::default()
        }))
    }
}
