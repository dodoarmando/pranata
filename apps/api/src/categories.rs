//! Categories (labels of News Posts and Events, with one built-in "Umum") and
//! Contact Categories (labels of Important Contacts). Both are status-less
//! ordered lists of names that other content points at (D-28, D-23). Every
//! write holds its change, Audit Entry and cache purge job in one transaction
//! and returns the job's id; writes lock the Village row first, so they are
//! serialised and number positions safely (D-35).

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::writes::{self, Outcome, enqueue_purge, invalid, lock_village};
use crate::{
    ApiError,
    audit::{self, AuditAction, NewAuditEntry},
    content::{events, news},
    ids::{CategoryId, ContactCategoryId, UserId},
    ordering,
};

const NAME_MAX: usize = 40;
/// How many of each list there may be, the built-in Category included.
const ITEMS_MAX: i64 = 30;

/// A Category as the admin screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct Category {
    pub id: CategoryId,
    pub name: String,
    /// The built-in "Umum": it may be renamed but never deleted.
    pub is_builtin: bool,
}

/// A Contact Category as the admin screen shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContactCategory {
    pub id: ContactCategoryId,
    pub name: String,
}

/// A Category on the public filters.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicCategory {
    pub id: CategoryId,
    pub name: String,
}

/// A new Category, placed after the others.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewCategory {
    /// Trimmed, 1 to 40 characters, unique ignoring case.
    pub name: String,
}

/// The new name of a Category.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CategoryUpdate {
    /// Trimmed, 1 to 40 characters, unique ignoring case.
    pub name: String,
}

/// The complete list of Category ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CategoryOrder {
    pub ids: Vec<Uuid>,
}

/// A new Contact Category, placed after the others.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewContactCategory {
    /// Trimmed, 1 to 40 characters, unique ignoring case.
    pub name: String,
}

/// The new name of a Contact Category.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContactCategoryUpdate {
    /// Trimmed, 1 to 40 characters, unique ignoring case.
    pub name: String,
}

/// The complete list of Contact Category ids, in the new order.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContactCategoryOrder {
    pub ids: Vec<Uuid>,
}

/// A stored label, whichever list it is in.
struct Row {
    id: Uuid,
    name: String,
    is_builtin: bool,
}

impl From<Row> for Category {
    fn from(row: Row) -> Self {
        Self {
            id: CategoryId(row.id),
            name: row.name,
            is_builtin: row.is_builtin,
        }
    }
}

impl From<Row> for ContactCategory {
    fn from(row: Row) -> Self {
        Self {
            id: ContactCategoryId(row.id),
            name: row.name,
        }
    }
}

/// The audited field.
#[derive(Serialize)]
struct Tracked {
    name: String,
}

fn validated_name(name: &str) -> Result<String, ApiError> {
    let name = name.trim().to_owned();
    if (1..=NAME_MAX).contains(&name.chars().count()) {
        Ok(name)
    } else {
        Err(ApiError::Validation(vec![invalid("name", "name_length")]))
    }
}

/// The ids of the built-in Category, for News Posts and Events saved without
/// one (Tasks 7 and 9).
///
/// # Errors
/// Fails when reading fails or the built-in Category is gone.
pub async fn default_category(conn: &mut PgConnection) -> anyhow::Result<CategoryId> {
    sqlx::query_scalar!(r#"SELECT id AS "id: CategoryId" FROM categories WHERE is_builtin"#)
        .fetch_one(conn)
        .await
        .context("reading the built-in category")
}

/// Whether another table still points at the row. `ON DELETE RESTRICT` reports
/// SQLSTATE `23001` (`restrict_violation`) and `NO ACTION` reports `23503`
/// (`foreign_key_violation`); both mean the same here.
fn is_in_use(error: &sqlx::Error) -> bool {
    error
        .as_database_error()
        .is_some_and(|error| matches!(error.code().as_deref(), Some("23001" | "23503")))
}

/// News Posts and Events carry their Category's name in their search text, so
/// a rename rewrites it (in the rename's transaction).
async fn refresh_search_text(conn: &mut PgConnection, id: Uuid, name: &str) -> anyhow::Result<()> {
    news::refresh_category_search_text(conn, CategoryId(id), name).await?;
    events::refresh_category_search_text(conn, CategoryId(id), name).await
}

/// Nothing carries a Contact Category's name in its search text.
#[allow(clippy::unused_async)]
async fn nothing_to_refresh(_: &mut PgConnection, _: Uuid, _: &str) -> anyhow::Result<()> {
    Ok(())
}

/// Generates the operations of one list. SQL differs only in the table name
/// and in how the built-in flag is read (`contact_categories` has none).
macro_rules! label_list {
    (
        $module:ident, $view:ty, $id:ty,
        name_key: $name_key:literal,
        select: $select:literal,
        lock: $lock:literal,
        count: $count:literal,
        insert: $insert:literal,
        rename: $rename:literal,
        renamed: $renamed:path,
        delete: $delete:literal,
        ids: $ids:literal,
        order: $order:literal,
        object_type: $object_type:literal,
        noun: $noun:literal,
        plural: $plural:literal,
        not_found: $not_found:literal,
        taken: $taken:literal,
        in_use: $in_use:literal
    ) => {
        pub mod $module {
            use super::*;

            const OBJECT_TYPE: &str = $object_type;
            const NAME_KEY: &str = $name_key;

            fn not_found() -> ApiError {
                ApiError::NotFound($not_found)
            }

            /// Map a unique violation on the name to the problem it means.
            fn taken(error: sqlx::Error) -> ApiError {
                let is_name = error.as_database_error().is_some_and(|error| {
                    error.is_unique_violation() && error.constraint() == Some(NAME_KEY)
                });
                if is_name {
                    ApiError::Conflict($taken)
                } else {
                    ApiError::from(error)
                }
            }

            /// Every label, in order.
            ///
            /// # Errors
            /// Fails when reading fails.
            pub async fn list(db: &PgPool) -> Result<Vec<$view>, ApiError> {
                let rows = sqlx::query_as!(Row, $select)
                    .fetch_all(db)
                    .await
                    .context(concat!("reading the ", $plural))?;
                Ok(rows.into_iter().map(Into::into).collect())
            }

            /// Add a label after the others.
            ///
            /// # Errors
            /// 422 `validation_failed` (field `name`, codes `name_length`,
            /// `too_many_items`); 409 name taken; 404 `village_not_initialized`.
            pub async fn create(
                db: &PgPool,
                actor: UserId,
                name: &str,
            ) -> Result<($view, i64), ApiError> {
                let name = validated_name(name)?;
                let mut tx = db.begin().await.context("starting transaction")?;
                lock_village(&mut tx).await?;
                let count = sqlx::query_scalar!($count)
                    .fetch_one(&mut *tx)
                    .await
                    .context(concat!("counting the ", $plural))?;
                if count >= ITEMS_MAX {
                    return Err(ApiError::Validation(vec![invalid(
                        "name",
                        "too_many_items",
                    )]));
                }
                let row = sqlx::query_as!(Row, $insert, name,)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(taken)?;
                audit::record(
                    &mut tx,
                    NewAuditEntry {
                        actor: Some(actor),
                        action: AuditAction::Create,
                        object_type: OBJECT_TYPE,
                        object_id: row.id.to_string(),
                        summary: format!(concat!("Created ", $noun, " {}"), row.name),
                        changes: Vec::new(),
                    },
                )
                .await?;
                let job = enqueue_purge(&mut tx).await?;
                tx.commit()
                    .await
                    .context(concat!("committing the ", $noun))?;
                Ok((row.into(), job))
            }

            /// Rename a label.
            ///
            /// # Errors
            /// 422 `validation_failed` (field `name`, code `name_length`);
            /// 404 not found; 409 name taken.
            pub async fn rename(
                db: &PgPool,
                actor: UserId,
                id: $id,
                name: &str,
            ) -> Result<Outcome<$view>, ApiError> {
                let name = validated_name(name)?;
                let mut tx = db.begin().await.context("starting transaction")?;
                lock_village(&mut tx).await?;
                let before = sqlx::query_as!(Row, $lock, id.0,)
                    .fetch_optional(&mut *tx)
                    .await
                    .context(concat!("locking the ", $noun))?
                    .ok_or_else(not_found)?;
                let changes = audit::diff(
                    &Tracked {
                        name: before.name.clone(),
                    },
                    &Tracked { name: name.clone() },
                );
                if changes.is_empty() {
                    return writes::unchanged(tx, before.into()).await;
                }
                let after = sqlx::query_as!(Row, $rename, id.0, name,)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(taken)?;
                $renamed(&mut tx, id.0, &after.name).await?;
                audit::record(
                    &mut tx,
                    NewAuditEntry {
                        actor: Some(actor),
                        action: AuditAction::Update,
                        object_type: OBJECT_TYPE,
                        object_id: id.0.to_string(),
                        summary: format!(concat!("Updated ", $noun, " {}"), after.name),
                        changes,
                    },
                )
                .await?;
                let job = enqueue_purge(&mut tx).await?;
                tx.commit()
                    .await
                    .context(concat!("committing the ", $noun))?;
                Ok(Outcome::Changed {
                    value: after.into(),
                    purge_job: Some(job),
                })
            }

            /// Delete a label nothing refers to.
            ///
            /// # Errors
            /// 404 not found; 409 `category_builtin` for the built-in Category;
            /// 409 in use when another row still refers to it.
            pub async fn delete(db: &PgPool, actor: UserId, id: $id) -> Result<i64, ApiError> {
                let mut tx = db.begin().await.context("starting transaction")?;
                lock_village(&mut tx).await?;
                let row = sqlx::query_as!(Row, $lock, id.0,)
                    .fetch_optional(&mut *tx)
                    .await
                    .context(concat!("locking the ", $noun))?
                    .ok_or_else(not_found)?;
                if row.is_builtin {
                    return Err(ApiError::Conflict("category_builtin"));
                }
                sqlx::query!($delete, id.0)
                    .execute(&mut *tx)
                    .await
                    .map_err(|error| {
                        if is_in_use(&error) {
                            ApiError::Conflict($in_use)
                        } else {
                            ApiError::from(error)
                        }
                    })?;
                audit::record(
                    &mut tx,
                    NewAuditEntry {
                        actor: Some(actor),
                        action: AuditAction::Delete,
                        object_type: OBJECT_TYPE,
                        object_id: id.0.to_string(),
                        summary: format!(concat!("Deleted ", $noun, " {}"), row.name),
                        changes: Vec::new(),
                    },
                )
                .await?;
                let job = enqueue_purge(&mut tx).await?;
                tx.commit().await.context("committing the deletion")?;
                Ok(job)
            }

            /// Put the labels in the submitted order. `None` when it is already
            /// the current order: nothing is written.
            ///
            /// # Errors
            /// 422 `order_mismatch` unless `ids` is exactly the current labels.
            pub async fn reorder(
                db: &PgPool,
                actor: UserId,
                ids: &[Uuid],
            ) -> Result<Option<i64>, ApiError> {
                let mut tx = db.begin().await.context("starting transaction")?;
                lock_village(&mut tx).await?;
                let current = sqlx::query_scalar!($ids)
                    .fetch_all(&mut *tx)
                    .await
                    .context(concat!("reading the ", $plural))?;
                ordering::check_order(ids, &current)?;
                if ids == current.as_slice() {
                    tx.commit()
                        .await
                        .context("ending a reorder that changed nothing")?;
                    return Ok(None);
                }
                let numbers: Vec<i32> = (0..).take(ids.len()).collect();
                sqlx::query!($order, ids, &numbers,)
                    .execute(&mut *tx)
                    .await
                    .context(concat!("reordering the ", $plural))?;
                writes::record_reorder(&mut tx, actor, OBJECT_TYPE, $plural).await?;
                let job = enqueue_purge(&mut tx).await?;
                tx.commit().await.context("committing the order")?;
                Ok(Some(job))
            }
        }
    };
}

label_list!(
    category, Category, CategoryId,
    name_key: "categories_name_key",
    select: "SELECT id, name, is_builtin FROM categories ORDER BY position, id",
    lock: "SELECT id, name, is_builtin FROM categories WHERE id = $1 FOR UPDATE",
    count: r#"SELECT count(*) AS "n!" FROM categories"#,
    insert: "INSERT INTO categories (name, position)
             VALUES ($1, (SELECT COALESCE(MAX(position), 0) + 1 FROM categories))
             RETURNING id, name, is_builtin",
    rename: "UPDATE categories SET name = $2 WHERE id = $1 RETURNING id, name, is_builtin",
    renamed: refresh_search_text,
    delete: "DELETE FROM categories WHERE id = $1",
    ids: "SELECT id FROM categories ORDER BY position, id",
    order: "UPDATE categories SET position = t.position
            FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
            WHERE categories.id = t.id",
    object_type: "category",
    noun: "category",
    plural: "Categories",
    not_found: "category_not_found",
    taken: "category_name_taken",
    in_use: "category_in_use"
);

label_list!(
    contact_category, ContactCategory, ContactCategoryId,
    name_key: "contact_categories_name_key",
    select: r#"SELECT id, name, false AS "is_builtin!" FROM contact_categories ORDER BY position, id"#,
    lock: r#"SELECT id, name, false AS "is_builtin!" FROM contact_categories WHERE id = $1 FOR UPDATE"#,
    count: r#"SELECT count(*) AS "n!" FROM contact_categories"#,
    insert: r#"INSERT INTO contact_categories (name, position)
              VALUES ($1, (SELECT COALESCE(MAX(position), 0) + 1 FROM contact_categories))
              RETURNING id, name, false AS "is_builtin!""#,
    rename: r#"UPDATE contact_categories SET name = $2 WHERE id = $1
              RETURNING id, name, false AS "is_builtin!""#,
    renamed: nothing_to_refresh,
    delete: "DELETE FROM contact_categories WHERE id = $1",
    ids: "SELECT id FROM contact_categories ORDER BY position, id",
    order: "UPDATE contact_categories SET position = t.position
            FROM unnest($1::uuid[], $2::int[]) AS t(id, position)
            WHERE contact_categories.id = t.id",
    object_type: "contact_category",
    noun: "contact category",
    plural: "Contact Categories",
    not_found: "contact_category_not_found",
    taken: "contact_category_name_taken",
    in_use: "contact_category_in_use"
);

/// The Categories of the public filters, in order.
///
/// # Errors
/// 404 `village_not_initialized` before the Village exists.
pub async fn public(db: &PgPool) -> Result<Vec<PublicCategory>, ApiError> {
    writes::ensure_village(db).await?;
    Ok(category::list(db)
        .await?
        .into_iter()
        .map(|category| PublicCategory {
            id: category.id,
            name: category.name,
        })
        .collect())
}
