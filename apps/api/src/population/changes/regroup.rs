//! A split or a join: members of one or more Families form a new one, or join
//! one that is there. They stay in the Village.

use std::{collections::HashSet, mem::take};

use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::Date;
use utoipa::ToSchema;

use super::{
    ChangeHeader, Dated, FamilyAsRead, FamilyStep, NewHead, Now, Plan, Recorded, Standing, Step,
    lock_all_as_read, record, stay, used_again,
};
use crate::{
    ApiError, FieldError,
    ids::{FamilyId, RegionUnitId, ResidentId, UserId},
    population::{
        access::Mode,
        families::{
            FamilyFields, Member, Person, ResidentState, StoredFamily, StoredMember,
            check::{
                MEMBERS_MAX, card_holder, check_born_by, check_entry, check_niks, check_rt,
                check_rt_of, checked_card, valid,
            },
            family_not_found,
            store::read,
        },
        lists::Relationship,
        numbers::Number16,
        recap::ChangeKind,
    },
    writes::invalid,
};

/// The Family that people go to.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum RegroupTarget {
    /// A new one, which comes into being on the date of the change.
    New {
        /// The client makes it up once per form.
        id: FamilyId,
        /// 16 digits, or `null` while it is not known. No other Family has it,
        /// also none that nobody lives in any more: that one is `existing`.
        card_number: Option<String>,
        #[schema(value_type = uuid::Uuid)]
        rt_id: RegionUnitId,
        /// At most 200 characters.
        address: Option<String>,
    },
    /// One that is there, also when nobody lives in it any more.
    Existing(FamilyAsRead),
}

/// Someone who goes to the other Family.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Mover {
    pub resident: ResidentId,
    /// To the head of the Family they go to.
    pub relationship: Relationship,
}

#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RegroupInput {
    pub header: ChangeHeader,
    pub target: RegroupTarget,
    /// In the order of the card, after those who are on it already.
    #[schema(min_items = 1, max_items = 40)]
    pub movers: Vec<Mover>,
    /// Every Family that one of them leaves.
    #[schema(min_items = 1, max_items = 40)]
    pub sources: Vec<FamilyAsRead>,
    /// One for each Family whose head goes while others stay.
    #[serde(default)]
    pub new_heads: Vec<NewHead>,
}

/// Record that people formed a Family or joined another one.
///
/// # Errors
/// As every change: 409 `population_not_locked` or `stale_write`, about the
/// Families that changed since; 422 `event_date_future` or
/// `event_date_too_early`; 403 `resident_data_mode_mismatch`. Also 404
/// `family_not_found`; 422 `new_head_needed`, about the Family that needs one,
/// or `validation_failed`.
pub async fn record_regroup(
    db: &PgPool,
    actor: UserId,
    mode: Mode,
    input: RegroupInput,
    clock: Now,
) -> Result<Recorded, ApiError> {
    record(db, actor, mode, input, clock).await
}

impl Dated for RegroupInput {
    const KIND: ChangeKind = ChangeKind::Regroup;
    const SUMMARY: &'static str = "Recorded a split or join";

    fn header(&self) -> &ChangeHeader {
        &self.header
    }

    async fn plan(self, conn: &mut PgConnection, _today: Date) -> Result<Plan, ApiError> {
        let mut errors = Vec::new();
        let mut families = self.sources;
        check_sources(&families, &self.target, &mut errors);
        let new = match self.target {
            RegroupTarget::New {
                id,
                card_number,
                rt_id,
                address,
            } => {
                let card = checked_card(rt_id, card_number.as_deref(), address, &mut errors);
                check_rt(conn, rt_id, &mut errors).await?;
                Some((id, card))
            }
            RegroupTarget::Existing(family) => {
                check_rt_of(conn, family.family, &mut errors).await?;
                families.push(family);
                None
            }
        };
        valid(take(&mut errors))?;

        let mut sources = lock_all_as_read(conn, &families).await?;
        let target = match new {
            Some((id, card)) => Target::new(conn, id, card, &mut errors).await?,
            None => Target::existing(sources.pop().ok_or_else(family_not_found)?),
        };
        let coming = who_comes(&sources, &self.movers, &mut errors);
        // What follows would only repeat that someone is missing.
        valid(take(&mut errors))?;

        let movers: Vec<&StoredMember> = coming.iter().map(|one| one.member).collect();
        check_born_by(&movers, self.header.happened_on, &mut errors);
        target.check(&coming, &mut errors);
        let mut people = target.enter(&coming);
        let going: Vec<ResidentId> = movers.iter().map(|member| member.id).collect();
        for source in &sources {
            let mut new_heads = self.new_heads.iter().enumerate();
            let new_head = new_heads
                .find(|(_, new_head)| new_head.family == source.id)
                .map(|(index, new_head)| (new_heads_at(index), new_head));
            people.extend(stay(source, &going, new_head, &mut errors)?);
        }
        check_new_heads(&sources, &self.new_heads, &mut errors);
        valid(errors)?;
        Ok(Plan {
            place: None,
            people,
            families: target.step.into_iter().collect(),
        })
    }
}

/// How a field error names one of the new heads.
fn new_heads_at(index: usize) -> String {
    format!("new_heads.{index}")
}

/// Every Family that someone leaves stands once in the form, and none is the one
/// they go to.
fn check_sources(sources: &[FamilyAsRead], target: &RegroupTarget, errors: &mut Vec<FieldError>) {
    let mut seen = HashSet::new();
    if let RegroupTarget::Existing(target) = target {
        seen.insert(target.family);
    }
    if sources.is_empty() {
        errors.push(invalid("sources", "required"));
    } else if sources.len() > MEMBERS_MAX {
        errors.push(invalid("sources", "too_many_items"));
    } else if !sources.iter().all(|source| seen.insert(source.family)) {
        errors.push(invalid("sources", "invalid"));
    }
}

/// Each new head is for another Family that someone leaves.
fn check_new_heads(sources: &[StoredFamily], new_heads: &[NewHead], errors: &mut Vec<FieldError>) {
    let mut left: HashSet<FamilyId> = sources.iter().map(|source| source.id).collect();
    for (index, new_head) in new_heads.iter().enumerate() {
        if !left.remove(&new_head.family) {
            let field = format!("{}.family", new_heads_at(index));
            errors.push(invalid(&field, "invalid"));
        }
    }
}

/// Someone who goes to the target.
struct Coming<'a> {
    from: FamilyId,
    member: &'a StoredMember,
    /// What they become there.
    relationship: Relationship,
}

/// The movers as they are recorded. Each is an active member of a source, and
/// somebody leaves every source.
fn who_comes<'a>(
    sources: &'a [StoredFamily],
    movers: &[Mover],
    errors: &mut Vec<FieldError>,
) -> Vec<Coming<'a>> {
    let mut coming: Vec<Coming<'a>> = Vec::with_capacity(movers.len());
    for (index, mover) in movers.iter().enumerate() {
        let found = sources.iter().find_map(|source| {
            let mut members = source.members.iter();
            let member = members.find(|one| one.id == mover.resident && one.is_active());
            member.map(|member| (source.id, member))
        });
        match found {
            Some((from, member)) if coming.iter().all(|one| one.member.id != member.id) => {
                coming.push(Coming {
                    from,
                    member,
                    relationship: mover.relationship,
                });
            }
            _ => errors.push(invalid(&format!("movers.{index}.resident"), "invalid")),
        }
    }
    if movers.is_empty() {
        errors.push(invalid("movers", "required"));
    } else if !sources
        .iter()
        .all(|source| coming.iter().any(|one| one.from == source.id))
    {
        errors.push(invalid("sources", "invalid"));
    }
    coming
}

/// Where people go, once it is read.
struct Target {
    id: FamilyId,
    card_number: Option<Number16>,
    /// Who is on its card already.
    members: Vec<StoredMember>,
    /// What becomes of the Family itself; nothing when people live in it.
    step: Option<FamilyStep>,
}

impl Target {
    /// # Errors
    /// 409 `stale_write` when another form made a Family under this id.
    async fn new(
        conn: &mut PgConnection,
        id: FamilyId,
        card: FamilyFields,
        errors: &mut Vec<FieldError>,
    ) -> Result<Self, ApiError> {
        if read(conn, id).await?.is_some() {
            return Err(ApiError::Conflict("stale_write"));
        }
        if let Some(number) = &card.card_number
            && card_holder(conn, number).await?.is_some()
        {
            errors.push(invalid("card_number", "card_number_taken"));
        }
        Ok(Self {
            id,
            card_number: card.card_number.clone(),
            members: Vec::new(),
            step: Some(FamilyStep {
                id,
                before: None,
                after: card,
                writes_address: true,
            }),
        })
    }

    fn existing(family: StoredFamily) -> Self {
        Self {
            id: family.id,
            step: used_again(&family),
            card_number: family.card.card_number,
            members: family.members,
        }
    }

    /// With them it fits on the form, has one head, and no NIK that is the number
    /// of its card.
    fn check(&self, coming: &[Coming<'_>], errors: &mut Vec<FieldError>) {
        let members: Vec<Member> = coming
            .iter()
            .map(|one| Member {
                id: Some(one.member.id),
                person: Person {
                    relationship: one.relationship,
                    ..one.member.person.clone()
                },
            })
            .collect();
        let mut found = Vec::new();
        check_entry(&self.members, &members, &mut found);
        check_niks(self.card_number.as_ref(), &members, &mut found);
        // The checks know them as the members of a form.
        errors.extend(found.into_iter().map(|error| FieldError {
            field: error.field.replacen("members", "movers", 1),
            ..error
        }));
    }

    /// Put them on the card, after everyone who is on it.
    fn enter(&self, coming: &[Coming<'_>]) -> Vec<Step> {
        let last = self.members.iter().map(|member| member.position).max();
        coming
            .iter()
            .zip(last.unwrap_or(0) + 1..)
            .map(|(one, position)| Step {
                after: Standing {
                    family: self.id,
                    state: ResidentState::Active,
                    relationship: one.relationship,
                },
                position,
                ..Step::on_card(one.from, one.member)
            })
            .collect()
    }
}
