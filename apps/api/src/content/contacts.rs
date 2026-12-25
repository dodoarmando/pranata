//! Important Contacts: a name, a phone number and a short description, shown
//! on the public site grouped under their Contact Category (D-23, D-38,
//! D-39). They move through the workflow like other content but have no Slug
//! and no page of their own. The content item's title holds the name.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{
    ContentAuthor, ContentKind, ContentStatus, lock_item, optional_text, search_text,
    validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{ContactCategoryId, ContentId, UserId},
    writes::{self, Outcome, enqueue_purge, invalid},
};

const KIND: ContentKind = ContentKind::ImportantContact;
const DESCRIPTION_MAX: usize = 200;
const PHONE_LENGTH: std::ops::RangeInclusive<usize> = 3..=20;
const PHONE_MIN_DIGITS: usize = 3;

/// An Important Contact as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct ImportantContact {
    pub id: ContentId,
    /// The name.
    pub title: String,
    pub phone: String,
    pub description: Option<String>,
    pub contact_category_id: ContactCategoryId,
    pub status: ContentStatus,
    pub author: ContentAuthor,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub first_published_at: Option<OffsetDateTime>,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
    /// Whether the signed-in User may edit it (D-23).
    pub can_edit: bool,
}

/// A new Important Contact, saved as a Draft by its author.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewImportantContact {
    /// The name; trimmed, 1 to 150 characters.
    pub title: String,
    /// 3 to 20 characters of digits, spaces, `+`, `-`, `(` and `)`, with at
    /// least three digits.
    pub phone: String,
    /// At most 200 characters, or `null` for none.
    pub description: Option<String>,
    pub contact_category_id: ContactCategoryId,
}

/// Every field of an Important Contact, as its editor saves it. The nullable
/// `description` is required too: `null` clears it, a missing key is a 422
/// (`required`), so a partial body never resets it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportantContactUpdate {
    pub title: String,
    pub phone: String,
    /// At most 200 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub description: Option<Option<String>>,
    pub contact_category_id: ContactCategoryId,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// A Published Important Contact in the public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicContact {
    pub name: String,
    pub phone: String,
    /// The `tel:` link for the phone.
    pub tel: String,
    pub description: Option<String>,
}

/// The Contact Category of a public group.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicContactCategory {
    pub id: ContactCategoryId,
    pub name: String,
}

/// The Published Important Contacts of one Contact Category.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicContactGroup {
    pub category: PublicContactCategory,
    /// By name, ascending.
    pub contacts: Vec<PublicContact>,
}

/// The validated fields of a write.
struct Fields {
    title: String,
    phone: String,
    description: Option<String>,
    category: ContactCategoryId,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    phone: &'a str,
    description: Option<&'a str>,
    contact_category_id: ContactCategoryId,
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            phone: &self.phone,
            description: self.description.as_deref(),
            contact_category_id: self.category,
        }
    }

    fn search_text(&self) -> String {
        search_text(&[
            &self.title,
            &self.phone,
            self.description.as_deref().unwrap_or_default(),
        ])
    }
}

/// Whether `phone` (trimmed) is 3 to 20 characters of digits, spaces, `+`,
/// `-`, `(` and `)`, with at least three digits. Emergency numbers such as
/// 113 are valid.
fn valid_phone(phone: &str) -> bool {
    PHONE_LENGTH.contains(&phone.chars().count())
        && phone
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '+' | '-' | '(' | ')'))
        && phone.chars().filter(char::is_ascii_digit).count() >= PHONE_MIN_DIGITS
}

/// The `tel:` link for `phone`: its digits, keeping a leading `+`.
#[must_use]
pub fn tel_uri(phone: &str) -> String {
    let phone = phone.trim();
    let plus = if phone.starts_with('+') { "+" } else { "" };
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    format!("tel:{plus}{digits}")
}

/// Check every field; the Contact Category is looked up in the caller's
/// transaction and locked against deletion.
async fn validated(
    conn: &mut PgConnection,
    title: &str,
    phone: &str,
    description: Option<String>,
    category: ContactCategoryId,
) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let phone = phone.trim().to_owned();
    if !valid_phone(&phone) {
        errors.push(invalid("phone", "phone_invalid"));
    }
    let description = optional_text("description", description, DESCRIPTION_MAX, &mut errors);
    let exists = sqlx::query_scalar!(
        "SELECT id FROM contact_categories WHERE id = $1 FOR KEY SHARE",
        category.0
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the contact category")?
    .is_some();
    if !exists {
        errors.push(invalid("contact_category_id", "contact_category_not_found"));
    }
    if errors.is_empty() {
        Ok(Fields {
            title,
            phone,
            description,
            category,
        })
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// An Important Contact as `actor` sees it in the editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<ImportantContact, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  i.phone, i.description,
                  i.contact_category_id AS "contact_category_id: ContactCategoryId"
           FROM content_items c
           JOIN important_contacts i ON i.item_id = c.id
           JOIN users u ON u.id = c.author_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("reading the important contact")?
    .ok_or(ApiError::NotFound("content_not_found"))?;
    let status = ContentStatus::from_db(&row.status)?;
    let state = ItemState {
        author: row.author_id,
        status,
    };
    Ok(ImportantContact {
        id,
        title: row.title,
        phone: row.phone,
        description: row.description,
        contact_category_id: row.contact_category_id,
        status,
        author: ContentAuthor {
            id: row.author_id,
            display_name: row.display_name,
        },
        first_published_at: row.first_published_at,
        updated_at: row.updated_at,
        can_edit: workflow::can_edit(actor, &state).is_ok(),
    })
}

/// An Important Contact for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(db: &PgPool, actor: &Actor, id: ContentId) -> Result<ImportantContact, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id).await
}

/// Save a new Important Contact as a Draft by `actor`. Nothing public
/// changes, so nothing is purged.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field
/// `phone`, code `phone_invalid`; field `description`, code `text_too_long`;
/// field `contact_category_id`, code `contact_category_not_found`).
pub async fn create(
    db: &PgPool,
    actor: &Actor,
    input: NewImportantContact,
) -> Result<ImportantContact, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.phone,
        input.description,
        input.contact_category_id,
    )
    .await?;
    let id = sqlx::query_scalar!(
        r#"INSERT INTO content_items (kind, title, author_id, search_text)
           VALUES ($1, $2, $3, $4) RETURNING id AS "id: ContentId""#,
        KIND.as_str(),
        fields.title,
        actor.id.0,
        fields.search_text(),
    )
    .fetch_one(&mut *tx)
    .await
    .context("saving the content item")?;
    sqlx::query!(
        "INSERT INTO important_contacts (item_id, contact_category_id, phone, description)
         VALUES ($1, $2, $3, $4)",
        id.0,
        fields.category.0,
        fields.phone,
        fields.description,
    )
    .execute(&mut *tx)
    .await
    .context("saving the important contact")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Created important contact {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id).await?;
    tx.commit()
        .await
        .context("committing the important contact")?;
    Ok(created)
}

/// Replace every field of an Important Contact. The edit rule is checked
/// under the row lock before the stale check. Purges only while it is
/// Published.
///
/// # Errors
/// 422 as for [`create`], and `required` for a missing `description`; 404
/// `content_not_found`; 403 `content_not_editable`; 409 `stale_write`.
pub async fn update(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
    input: ImportantContactUpdate,
) -> Result<Outcome<ImportantContact>, ApiError> {
    let Some(description) = input.description else {
        return Err(ApiError::Validation(vec![invalid(
            "description",
            "required",
        )]));
    };
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.phone,
        description,
        input.contact_category_id,
    )
    .await?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        r#"SELECT phone, description,
                  contact_category_id AS "contact_category_id: ContactCategoryId"
           FROM important_contacts WHERE item_id = $1"#,
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the important contact")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            phone: &before.phone,
            description: before.description.as_deref(),
            contact_category_id: before.contact_category_id,
        },
        &fields.tracked(),
    );
    if changes.is_empty() {
        let value = detail(&mut tx, actor, id).await?;
        return writes::unchanged(tx, value).await;
    }
    sqlx::query!(
        "UPDATE content_items SET title = $2, search_text = $3, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        fields.title,
        fields.search_text(),
    )
    .execute(&mut *tx)
    .await
    .context("updating the content item")?;
    sqlx::query!(
        "UPDATE important_contacts SET contact_category_id = $2, phone = $3, description = $4
         WHERE item_id = $1",
        id.0,
        fields.category.0,
        fields.phone,
        fields.description,
    )
    .execute(&mut *tx)
    .await
    .context("updating the important contact")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Updated important contact {}", fields.title),
            changes,
            residents: &[],
        },
    )
    .await?;
    let purge_job = if item.status == ContentStatus::Published {
        Some(enqueue_purge(&mut tx).await?)
    } else {
        None
    };
    let value = detail(&mut tx, actor, id).await?;
    tx.commit()
        .await
        .context("committing the important contact")?;
    Ok(Outcome::Changed { value, purge_job })
}

/// The Published Important Contacts by Contact Category, in the categories'
/// order and by name within one; a category without any is left out. The
/// route checks for the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(db: &PgPool) -> Result<Vec<PublicContactGroup>, ApiError> {
    let rows = sqlx::query!(
        r#"SELECT cc.id AS "category_id: ContactCategoryId", cc.name AS category_name,
                  c.title, i.phone, i.description
           FROM content_items c
           JOIN important_contacts i ON i.item_id = c.id
           JOIN contact_categories cc ON cc.id = i.contact_category_id
           WHERE c.kind = 'important_contact' AND c.status = 'published'
           ORDER BY cc.position, cc.id, lower(c.title), c.title, c.id"#
    )
    .fetch_all(db)
    .await
    .context("listing public contacts")?;
    let mut groups: Vec<PublicContactGroup> = Vec::new();
    for row in rows {
        let contact = PublicContact {
            tel: tel_uri(&row.phone),
            name: row.title,
            phone: row.phone,
            description: row.description,
        };
        match groups.last_mut() {
            Some(group) if group.category.id == row.category_id => group.contacts.push(contact),
            _ => groups.push(PublicContactGroup {
                category: PublicContactCategory {
                    id: row.category_id,
                    name: row.category_name,
                },
                contacts: vec![contact],
            }),
        }
    }
    Ok(groups)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_rule() {
        for ok in ["113", "(0761) 123-456", "+62 812 3456 7890"] {
            assert!(valid_phone(ok), "{ok}");
        }
        for bad in ["11", "1 1", "+-()", "0761-abc", &"1".repeat(21)] {
            assert!(!valid_phone(bad), "{bad}");
        }
    }
}
