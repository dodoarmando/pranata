//! Partners: the logo strip of the home page. A status-less ordered list, live
//! when saved (D-23). Every write holds its change, Audit Entry and cache
//! purge job in one transaction and returns the job's id; writes lock the
//! Village row first, so they are serialised and number positions safely
//! (D-35).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::media::{self, MediaRef};
use crate::village::settings::{ensure_logo_ready, https_url};
use crate::writes::{self, Outcome, enqueue_purge, invalid, lock_village};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{PartnerId, UserId},
    ordering,
};

const NAME_MAX: usize = 100;
const URL_MAX: usize = 500;
/// How many Partners there may be.
const ITEMS_MAX: i64 = 30;
const OBJECT_TYPE: &str = "partner";

/// A Partner as the admin screen shows it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Partner {
    pub id: PartnerId,
    pub name: String,
    pub logo: MediaRef,
    pub url: Option<String>,
}

/// A Partner on the home page.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicPartner {
    pub name: String,
    pub logo: MediaRef,
    pub url: Option<String>,
}

/// A new Partner, placed after the others.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewPartner {
    /// Trimmed, 1 to 100 characters.
    pub name: String,
    /// A ready image.
    pub logo_asset_id: Uuid,
    /// An `https` address of at most 500 characters, or `null` for none.
    pub url: Option<String>,
}

/// The whole Partner as an Administrator edited it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerUpdate {
    pub name: String,
    pub logo_asset_id: Uuid,
    pub url: Option<String>,
}

/// The complete list of Partner ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PartnerOrder {
    pub ids: Vec<Uuid>,
}

/// A stored Partner.
struct Row {
    id: Uuid,
    name: String,
    logo_asset_id: Uuid,
    url: Option<String>,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked {
    name: String,
    logo_asset_id: Uuid,
    url: Option<String>,
}

impl Tracked {
    fn of(row: &Row) -> Self {
        Self {
            name: row.name.clone(),
            logo_asset_id: row.logo_asset_id,
            url: row.url.clone(),
        }
    }
}

fn not_found() -> ApiError {
    ApiError::NotFound("partner_not_found")
}

/// The validated, trimmed fields of a write.
struct Fields {
    name: String,
    logo_asset_id: Uuid,
    url: Option<String>,
}

fn validated(name: &str, logo_asset_id: Uuid, url: Option<&str>) -> Result<Fields, ApiError> {
    let mut errors = Vec::new();
    let name = name.trim().to_owned();
    if !(1..=NAME_MAX).contains(&name.chars().count()) {
        errors.push(invalid("name", "name_length"));
    }
    let url = url
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_owned);
    if url
        .as_deref()
        .is_some_and(|url| url.chars().count() > URL_MAX || https_url(url).is_none())
    {
        errors.push(invalid("url", "url_invalid"));
    }
    if errors.is_empty() {
        Ok(Fields {
            name,
            logo_asset_id,
            url,
        })
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// Attach the logos to stored Partners.
async fn with_logos(db: &PgPool, rows: Vec<Row>) -> Result<Vec<Partner>, ApiError> {
    let assets: Vec<Uuid> = rows.iter().map(|row| row.logo_asset_id).collect();
    let logos = media::refs(db, &assets).await?;
    rows.into_iter()
        .map(|row| {
            let logo = logos
                .get(&row.logo_asset_id)
                .cloned()
                .context("reading the logo of a partner")?;
            Ok(Partner {
                id: PartnerId(row.id),
                name: row.name,
                logo,
                url: row.url,
            })
        })
        .collect()
}

async fn one(db: &PgPool, row: Row) -> Result<Partner, ApiError> {
    Ok(with_logos(db, vec![row]).await?.remove(0))
}

/// Every Partner, in order.
///
/// # Errors
/// Fails when reading fails.
pub async fn list(db: &PgPool) -> Result<Vec<Partner>, ApiError> {
    let rows = sqlx::query_as!(
        Row,
        "SELECT id, name, logo_asset_id, url FROM partners ORDER BY position, id"
    )
    .fetch_all(db)
    .await
    .context("reading the partners")?;
    with_logos(db, rows).await
}

/// The Partners of the home page, in order.
///
/// # Errors
/// 404 `village_not_initialized` before setup.
pub async fn public(db: &PgPool) -> Result<Vec<PublicPartner>, ApiError> {
    writes::ensure_village(db).await?;
    Ok(list(db)
        .await?
        .into_iter()
        .map(|partner| PublicPartner {
            name: partner.name,
            logo: partner.logo,
            url: partner.url,
        })
        .collect())
}

/// Add a Partner after the others.
///
/// # Errors
/// 422 `validation_failed` (field `name`, code `name_length`; field `url`,
/// code `url_invalid`; field `name`, code `too_many_items`), or `logo_not_ready`;
/// 404 `village_not_initialized`.
pub async fn create(
    db: &PgPool,
    actor: UserId,
    input: NewPartner,
) -> Result<(Partner, i64), ApiError> {
    let fields = validated(&input.name, input.logo_asset_id, input.url.as_deref())?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM partners"#)
        .fetch_one(&mut *tx)
        .await
        .context("counting the partners")?;
    if count >= ITEMS_MAX {
        return Err(ApiError::Validation(vec![invalid(
            "name",
            "too_many_items",
        )]));
    }
    ensure_logo_ready(&mut tx, fields.logo_asset_id).await?;
    let row = sqlx::query_as!(
        Row,
        "INSERT INTO partners (name, logo_asset_id, url, position)
         VALUES ($1, $2, $3, (SELECT COALESCE(MAX(position), 0) + 1 FROM partners))
         RETURNING id, name, logo_asset_id, url",
        fields.name,
        fields.logo_asset_id,
        fields.url,
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the partner")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Create,
            object_type: OBJECT_TYPE,
            object_id: row.id.to_string(),
            summary: format!("Created partner {}", row.name),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the partner")?;
    Ok((one(db, row).await?, job))
}

/// Replace a Partner's fields.
///
/// # Errors
/// 422 `validation_failed` as for [`create`], or `logo_not_ready`; 404
/// `partner_not_found`.
pub async fn update(
    db: &PgPool,
    actor: UserId,
    id: PartnerId,
    input: PartnerUpdate,
) -> Result<Outcome<Partner>, ApiError> {
    let fields = validated(&input.name, input.logo_asset_id, input.url.as_deref())?;
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let before = sqlx::query_as!(
        Row,
        "SELECT id, name, logo_asset_id, url FROM partners WHERE id = $1 FOR UPDATE",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await
    .context("locking the partner")?
    .ok_or_else(not_found)?;
    let changes = audit::diff(
        &Tracked::of(&before),
        &Tracked {
            name: fields.name.clone(),
            logo_asset_id: fields.logo_asset_id,
            url: fields.url.clone(),
        },
    );
    if changes.is_empty() {
        let current = one(db, before).await?;
        return writes::unchanged(tx, current).await;
    }
    if fields.logo_asset_id != before.logo_asset_id {
        ensure_logo_ready(&mut tx, fields.logo_asset_id).await?;
    }
    let after = sqlx::query_as!(
        Row,
        "UPDATE partners SET name = $2, logo_asset_id = $3, url = $4 WHERE id = $1
         RETURNING id, name, logo_asset_id, url",
        id.0,
        fields.name,
        fields.logo_asset_id,
        fields.url,
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the partner")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Update,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Updated partner {}", after.name),
            changes,
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the partner")?;
    Ok(Outcome::Changed {
        value: one(db, after).await?,
        purge_job: Some(job),
    })
}

/// Delete a Partner.
///
/// # Errors
/// 404 `partner_not_found`.
pub async fn delete(db: &PgPool, actor: UserId, id: PartnerId) -> Result<i64, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let name = sqlx::query_scalar!("DELETE FROM partners WHERE id = $1 RETURNING name", id.0)
        .fetch_optional(&mut *tx)
        .await
        .context("deleting the partner")?
        .ok_or_else(not_found)?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            action: AuditAction::Delete,
            object_type: OBJECT_TYPE,
            object_id: id.0.to_string(),
            summary: format!("Deleted partner {name}"),
            changes: Vec::new(),
        },
    )
    .await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the deletion")?;
    Ok(job)
}

/// Put the Partners in the submitted order. `None` when it is already the
/// current order: nothing is written.
///
/// # Errors
/// 422 `order_mismatch` unless `ids` is exactly the current Partners.
pub async fn reorder(db: &PgPool, actor: UserId, ids: &[Uuid]) -> Result<Option<i64>, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    lock_village(&mut tx).await?;
    let current = sqlx::query_scalar!("SELECT id FROM partners ORDER BY position, id")
        .fetch_all(&mut *tx)
        .await
        .context("reading the partners")?;
    ordering::check_order(ids, &current)?;
    if ids == current.as_slice() {
        tx.commit()
            .await
            .context("ending a reorder that changed nothing")?;
        return Ok(None);
    }
    let numbers: Vec<i32> = (0..).take(ids.len()).collect();
    sqlx::query!(
        "UPDATE partners SET position = t.position
         FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
         WHERE partners.id = t.id",
        ids,
        &numbers,
    )
    .execute(&mut *tx)
    .await
    .context("reordering the partners")?;
    writes::record_reorder(&mut tx, actor, OBJECT_TYPE, "Partners").await?;
    let job = enqueue_purge(&mut tx).await?;
    tx.commit().await.context("committing the order")?;
    Ok(Some(job))
}
