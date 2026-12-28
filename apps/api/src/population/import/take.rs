//! Recording the Families of a file that are ready, in one step (D-79).

use crate::population::summaries::IMPORTED;
use anyhow::Context;
use serde_json::Value;
use sqlx::{PgConnection, PgPool};
use time::Date;
use uuid::Uuid;

use super::{
    Choice, ImportLayout, ImportReport, SheetReader, check_open, count,
    judge::{NewFamily, judge},
    region::{Choices, Region},
    report,
    sheet::Listing,
    stored::Stored,
};
use crate::{
    ApiError,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    ids::{ResidentId, UserId},
    population::{
        access::Mode,
        families::Person,
        lists::{Citizenship, Education, MaritalStatus, Reads, Religion},
        numbers::Number16,
        progress::touch_rt,
        state,
    },
};

/// Hold off every other change until this transaction ends: first those of the
/// RTs that get a Family, then every save.
///
/// The RTs are held as a save holds its own, so a tick and a deactivation
/// wait. The mode on `families` is one that a save's first lock on a Family
/// already conflicts with: a save that holds one is waited for, and gets the
/// rest of what it needs. With a weaker mode it would wait here, behind us,
/// while we wait for it. The numbers' own lock is not needed, and taking it
/// after the tables would close a circle with a save that has it.
async fn lock(conn: &mut PgConnection, rts: &[Uuid]) -> Result<(), ApiError> {
    sqlx::query_scalar!(
        "SELECT id FROM region_units WHERE id = ANY($1) ORDER BY id FOR SHARE",
        rts
    )
    .fetch_all(&mut *conn)
    .await
    .context("locking the RTs")?;
    // Runtime queries: a utility statement has nothing to check.
    for statement in [
        "LOCK TABLE families IN EXCLUSIVE MODE",
        "LOCK TABLE residents IN EXCLUSIVE MODE",
    ] {
        sqlx::query(statement)
            .execute(&mut *conn)
            .await
            .context("locking the families")?;
    }
    Ok(())
}

/// Take over the Families of a file that are ready. It judges the file again,
/// so it needs no check before it. With nothing to take over it leaves no
/// trace.
///
/// # Errors
/// 409 `population_locked`; 422 `validation_failed`; 403
/// `resident_data_mode_mismatch`; 503 `import_busy`.
pub async fn take(
    db: &PgPool,
    sheets: &SheetReader,
    mode: Mode,
    actor: UserId,
    today: Date,
    file: &[u8],
    choices: Vec<Choice>,
) -> Result<ImportReport, ApiError> {
    check_open(db, mode).await?;
    let (layout, Listing { people, notes }) = sheets.read(file).await?;

    let mut tx = db.begin().await.context("starting transaction")?;
    state::begin_write(&mut tx, mode).await?;
    let region = Region::read(&mut tx).await?;
    let choices = Choices::new(choices, &region, &people)?;
    let rts = region.rts_of(&people, &choices);
    lock(&mut tx, &rts).await?;
    // An RT may have changed until it was held. One that this file leads to
    // only since then is not, and is not known.
    let region = Region::read(&mut tx).await?.only(&rts);
    let stored = Stored::read(&mut tx, &people, &rts).await?;
    let judged = judge(&people, &region, &choices, &stored, today);
    if !judged.ready.is_empty() {
        let residents = insert(&mut tx, &judged.ready).await?;
        let filled: Vec<Uuid> = judged.ready.iter().map(|f| f.card.rt_id.0).collect();
        touch_rt(&mut tx, &filled).await?;
        record(&mut tx, actor, layout, judged.ready.len(), &residents).await?;
        tx.commit().await.context("committing the import")?;
    }
    Ok(report(layout, notes, judged))
}

/// One entry for the whole file. It names nobody (D-69).
async fn record(
    conn: &mut PgConnection,
    actor: UserId,
    layout: ImportLayout,
    families: usize,
    residents: &[ResidentId],
) -> Result<(), ApiError> {
    let created = |field, value: Value| FieldChange::plain(field, Value::Null, value);
    audit::record(
        conn,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Import,
            object_type: "resident_import",
            object_id: Uuid::new_v4().to_string(),
            summary: IMPORTED.text().to_owned(),
            changes: vec![
                created("layout", layout.as_str().into()),
                created("families", count(families).into()),
                created("people", count(residents.len()).into()),
            ],
            residents,
        },
    )
    .await?;
    Ok(())
}

/// Write every Family with its members and answer with everyone's id.
async fn insert(
    conn: &mut PgConnection,
    families: &[NewFamily],
) -> Result<Vec<ResidentId>, ApiError> {
    let ids: Vec<Uuid> = families.iter().map(|_| Uuid::new_v4()).collect();
    let cards: Vec<Option<&str>> = families
        .iter()
        .map(|family| family.card.card_number.as_ref().map(Number16::as_str))
        .collect();
    let rts: Vec<Uuid> = families.iter().map(|family| family.card.rt_id.0).collect();
    let addresses: Vec<Option<&str>> = families
        .iter()
        .map(|family| family.card.address.as_deref())
        .collect();
    sqlx::query!(
        "INSERT INTO families (id, card_number, rt_id, address)
         SELECT * FROM unnest($1::uuid[], $2::text[], $3::uuid[], $4::text[])",
        &ids,
        &cards as &[Option<&str>],
        &rts,
        &addresses as &[Option<&str>],
    )
    .execute(&mut *conn)
    .await
    .context("saving the families")?;

    let mut family_ids = Vec::new();
    let mut positions: Vec<i16> = Vec::new();
    let mut people: Vec<&Person> = Vec::new();
    for (id, family) in ids.iter().zip(families) {
        for (position, member) in (1..).zip(&family.members) {
            family_ids.push(*id);
            positions.push(position);
            people.push(&member.person);
        }
    }
    let ids = sqlx::query_scalar!(
        "INSERT INTO residents
             (family_id, position, nik, nik_mismatch, name, sex, relationship, birth_date,
              birth_place, citizenship, religion, education, occupation, marital_status, reads,
              father_name, mother_name, notes)
         SELECT * FROM unnest(
             $1::uuid[], $2::smallint[], $3::text[], $4::boolean[], $5::text[], $6::text[],
             $7::text[], $8::date[], $9::text[], $10::text[], $11::text[], $12::text[],
             $13::smallint[], $14::text[], $15::text[], $16::text[], $17::text[], $18::text[])
         RETURNING id",
        &family_ids,
        &positions,
        &each(&people, |p| p.nik.as_ref().map(Number16::as_str)) as &[Option<&str>],
        &each(&people, Person::nik_mismatch),
        &each(&people, |p| p.name.as_str()) as &[&str],
        &each(&people, |p| p.sex.as_str()) as &[&str],
        &each(&people, |p| p.relationship.as_str()) as &[&str],
        &each(&people, |p| p.birth_date) as &[Option<Date>],
        &each(&people, |p| p.birth_place.as_deref()) as &[Option<&str>],
        &each(&people, |p| p.citizenship.map(Citizenship::as_str)) as &[Option<&str>],
        &each(&people, |p| p.religion.map(Religion::as_str)) as &[Option<&str>],
        &each(&people, |p| p.education.map(Education::as_str)) as &[Option<&str>],
        &each(&people, |p| p.occupation) as &[Option<i16>],
        &each(&people, |p| p.marital_status.map(MaritalStatus::as_str)) as &[Option<&str>],
        &each(&people, |p| p.reads.map(Reads::as_str)) as &[Option<&str>],
        &each(&people, |p| p.father_name.as_deref()) as &[Option<&str>],
        &each(&people, |p| p.mother_name.as_deref()) as &[Option<&str>],
        &each(&people, |p| p.notes.as_deref()) as &[Option<&str>],
    )
    .fetch_all(conn)
    .await
    .context("saving the residents")?;
    Ok(ids.into_iter().map(ResidentId).collect())
}

/// One column of the people.
fn each<'a, T>(people: &[&'a Person], field: impl Fn(&'a Person) -> T) -> Vec<T> {
    people.iter().map(|person| field(person)).collect()
}
