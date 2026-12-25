//! Transparency Documents: official budget and planning PDFs by fiscal year
//! (D-23, D-15, D-16, D-38, D-39). They move through the workflow like other
//! content but have no Slug and no page of their own; the content item's
//! title holds the document title. A PDF is a document Media Asset that is
//! publicly served only while a Published document references it: the
//! generic transitions of [`super`] call [`publish_file`], [`withdraw_file`]
//! and [`withdraw_file_of`] around their commit.

use anyhow::Context;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    ContentAuthor, ContentKind, ContentStatus, lock_item, optional_text, search_text,
    slug::slugify,
    validated_title,
    workflow::{self, Actor, ItemState},
};
use crate::{
    ApiError, AppState, FieldError,
    audit::{self, AuditAction, NewAuditEntry},
    ids::{ContentId, UserId},
    jobs::{self, Job},
    media::{self, document_public_path, variant_url},
    writes::{self, Outcome, enqueue_purge, invalid},
};

const KIND: ContentKind = ContentKind::TransparencyDocument;
const DESCRIPTION_MAX: usize = 300;
/// Documents per page of the public list.
pub const PUBLIC_PAGE: i64 = 20;
const YEARS: std::ops::RangeInclusive<i16> = 2000..=2100;
/// The download name of a document whose title has no letter or digit.
const NAME_FALLBACK: &str = "dokumen";

/// What a Transparency Document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentType {
    Apbdes,
    ApbdesAmendment,
    RealisationReport,
    Rkpdes,
    Rpjmdes,
    VillageRegulation,
    Other,
}

impl DocumentType {
    const ALL: [Self; 7] = [
        Self::Apbdes,
        Self::ApbdesAmendment,
        Self::RealisationReport,
        Self::Rkpdes,
        Self::Rpjmdes,
        Self::VillageRegulation,
        Self::Other,
    ];

    /// The snake case text stored in `transparency_documents.document_type`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Apbdes => "apbdes",
            Self::ApbdesAmendment => "apbdes_amendment",
            Self::RealisationReport => "realisation_report",
            Self::Rkpdes => "rkpdes",
            Self::Rpjmdes => "rpjmdes",
            Self::VillageRegulation => "village_regulation",
            Self::Other => "other",
        }
    }

    /// The type stored as `text`, or `None` for anything else.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text)
    }

    pub(super) fn from_db(text: &str) -> anyhow::Result<Self> {
        Self::parse(text).ok_or_else(|| anyhow::anyhow!("unknown stored document type {text}"))
    }

    /// The Indonesian label the sites show; search matches it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Apbdes => "APBDes",
            Self::ApbdesAmendment => "APBDes Perubahan",
            Self::RealisationReport => "Laporan realisasi",
            Self::Rkpdes => "RKPDes",
            Self::Rpjmdes => "RPJMDes",
            Self::VillageRegulation => "Peraturan desa",
            Self::Other => "Lainnya",
        }
    }
}

/// The PDF of a Transparency Document.
#[derive(Debug, Serialize, ToSchema)]
pub struct DocumentFile {
    /// The document Media Asset.
    pub id: Uuid,
    pub original_name: String,
    pub bytes: i64,
    /// Where the PDF is served; only while the document is Published.
    pub public_url: Option<String>,
}

/// A Transparency Document as its editor shows it.
#[derive(Debug, Serialize, ToSchema)]
pub struct TransparencyDocument {
    pub id: ContentId,
    pub title: String,
    pub document_type: DocumentType,
    pub fiscal_year: i16,
    pub description: Option<String>,
    pub file: DocumentFile,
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

/// A new Transparency Document, saved as a Draft by its author.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewTransparencyDocument {
    /// Trimmed, 1 to 150 characters.
    pub title: String,
    #[schema(value_type = DocumentType)]
    pub document_type: String,
    /// 2000 to 2100.
    pub fiscal_year: i64,
    /// At most 300 characters, or `null` for none.
    pub description: Option<String>,
    /// A document (PDF) Media Asset.
    pub file_asset_id: Uuid,
}

/// Every field of a Transparency Document, as its editor saves it. The
/// nullable `description` is required too: `null` clears it, a missing key is
/// a 422 (`required`), so a partial body never resets it.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct TransparencyDocumentUpdate {
    pub title: String,
    #[schema(value_type = DocumentType)]
    pub document_type: String,
    pub fiscal_year: i64,
    /// At most 300 characters, or `null` for none.
    #[serde(default, deserialize_with = "writes::present")]
    #[schema(value_type = Option<String>, required = true)]
    pub description: Option<Option<String>>,
    pub file_asset_id: Uuid,
    /// Opaque value; send back exactly as received.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// The file of a Published document in the public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicDocumentFile {
    /// Site-relative URL, `/media/{hex[0..2]}/{hex}.pdf`.
    pub url: String,
    pub bytes: i64,
    /// The download name: the title as a Slug, then `.pdf`.
    pub name: String,
}

/// A Published Transparency Document in the public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicDocument {
    pub title: String,
    pub document_type: DocumentType,
    pub fiscal_year: i16,
    pub description: Option<String>,
    pub file: PublicDocumentFile,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
}

/// A page of the public list.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicDocumentPage {
    pub items: Vec<PublicDocument>,
    /// Documents matching the filters, across pages.
    pub total: i64,
    /// The fiscal years of the Published documents of the `type` filter,
    /// newest first.
    pub years: Vec<i16>,
}

/// The validated fields of a write.
struct Fields {
    title: String,
    document_type: DocumentType,
    fiscal_year: i16,
    description: Option<String>,
    file: Uuid,
}

/// The audited fields.
#[derive(Serialize)]
struct Tracked<'a> {
    title: &'a str,
    document_type: DocumentType,
    fiscal_year: i16,
    description: Option<&'a str>,
    file_asset_id: Uuid,
}

impl Fields {
    fn tracked(&self) -> Tracked<'_> {
        Tracked {
            title: &self.title,
            document_type: self.document_type,
            fiscal_year: self.fiscal_year,
            description: self.description.as_deref(),
            file_asset_id: self.file,
        }
    }

    fn search_text(&self) -> String {
        search_text(&[
            &self.title,
            self.description.as_deref().unwrap_or_default(),
            self.document_type.label(),
            &self.fiscal_year.to_string(),
        ])
    }
}

/// A fiscal year between 2000 and 2100.
///
/// # Errors
/// A `year_invalid` error on `field` for anything else.
pub fn parse_year(field: &str, text: &str) -> Result<i16, FieldError> {
    text.trim()
        .parse::<i16>()
        .ok()
        .filter(|year| YEARS.contains(year))
        .ok_or_else(|| invalid(field, "year_invalid"))
}

/// Check every field; the file is looked up in the caller's transaction and
/// locked against changes.
async fn validated(
    conn: &mut PgConnection,
    title: &str,
    document_type: &str,
    fiscal_year: i64,
    description: Option<String>,
    file: Uuid,
) -> Result<Fields, ApiError> {
    let mut errors: Vec<FieldError> = Vec::new();
    let title = validated_title(title, &mut errors);
    let document_type = DocumentType::parse(document_type.trim()).unwrap_or_else(|| {
        errors.push(invalid("document_type", "invalid"));
        DocumentType::Other
    });
    let fiscal_year = parse_year("fiscal_year", &fiscal_year.to_string()).unwrap_or_else(|error| {
        errors.push(error);
        0
    });
    let description = optional_text("description", description, DESCRIPTION_MAX, &mut errors);
    let kind = sqlx::query_scalar!(
        "SELECT kind FROM media_assets WHERE id = $1 FOR KEY SHARE",
        file
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the file asset")?;
    if kind.as_deref() != Some("document") {
        errors.push(invalid("file_asset_id", "file_not_pdf"));
    }
    if errors.is_empty() {
        Ok(Fields {
            title,
            document_type,
            fiscal_year,
            description,
            file,
        })
    } else {
        Err(ApiError::Validation(errors))
    }
}

/// A Transparency Document as `actor` sees it in the editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn detail(
    conn: &mut PgConnection,
    actor: &Actor,
    id: ContentId,
) -> Result<TransparencyDocument, ApiError> {
    let row = sqlx::query!(
        r#"SELECT c.title, c.status, c.author_id AS "author_id: UserId",
                  u.display_name, c.first_published_at, c.updated_at,
                  d.document_type, d.fiscal_year, d.description, d.file_asset_id,
                  a.original_name, a.bytes, a.sha256
           FROM content_items c
           JOIN transparency_documents d ON d.item_id = c.id
           JOIN media_assets a ON a.id = d.file_asset_id
           JOIN users u ON u.id = c.author_id
           WHERE c.id = $1"#,
        id.0
    )
    .fetch_optional(conn)
    .await
    .context("reading the transparency document")?
    .ok_or(ApiError::NotFound("content_not_found"))?;
    let status = ContentStatus::from_db(&row.status)?;
    let state = ItemState {
        author: row.author_id,
        status,
    };
    let public_url = (status == ContentStatus::Published)
        .then(|| variant_url(&document_public_path(&media::hex(&row.sha256))));
    Ok(TransparencyDocument {
        id,
        title: row.title,
        document_type: DocumentType::from_db(&row.document_type)?,
        fiscal_year: row.fiscal_year,
        description: row.description,
        file: DocumentFile {
            id: row.file_asset_id,
            original_name: row.original_name,
            bytes: row.bytes,
            public_url,
        },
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

/// A Transparency Document for its editor.
///
/// # Errors
/// 404 `content_not_found`.
pub async fn get(
    db: &PgPool,
    actor: &Actor,
    id: ContentId,
) -> Result<TransparencyDocument, ApiError> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    detail(&mut conn, actor, id).await
}

/// Save a new Transparency Document as a Draft by `actor`. Nothing public
/// changes, so nothing is purged and no file is copied.
///
/// # Errors
/// 422 `validation_failed` (field `title`, code `title_length`; field
/// `document_type`, code `invalid`; field `fiscal_year`, code `year_invalid`;
/// field `description`, code `text_too_long`; field `file_asset_id`, code
/// `file_not_pdf`).
pub async fn create(
    db: &PgPool,
    actor: &Actor,
    input: NewTransparencyDocument,
) -> Result<TransparencyDocument, ApiError> {
    let mut tx = db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.document_type,
        input.fiscal_year,
        input.description,
        input.file_asset_id,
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
        "INSERT INTO transparency_documents
             (item_id, document_type, fiscal_year, description, file_asset_id)
         VALUES ($1, $2, $3, $4, $5)",
        id.0,
        fields.document_type.as_str(),
        fields.fiscal_year,
        fields.description,
        fields.file,
    )
    .execute(&mut *tx)
    .await
    .context("saving the transparency document")?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Create,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Created transparency document {}", fields.title),
            changes: Vec::new(),
            residents: &[],
        },
    )
    .await?;
    let created = detail(&mut tx, actor, id).await?;
    tx.commit()
        .await
        .context("committing the transparency document")?;
    Ok(created)
}

/// Write an edited document's two rows.
async fn store(conn: &mut PgConnection, id: ContentId, fields: &Fields) -> Result<(), ApiError> {
    sqlx::query!(
        "UPDATE content_items SET title = $2, search_text = $3, updated_at = clock_timestamp()
         WHERE id = $1",
        id.0,
        fields.title,
        fields.search_text(),
    )
    .execute(&mut *conn)
    .await
    .context("updating the content item")?;
    sqlx::query!(
        "UPDATE transparency_documents
         SET document_type = $2, fiscal_year = $3, description = $4, file_asset_id = $5
         WHERE item_id = $1",
        id.0,
        fields.document_type.as_str(),
        fields.fiscal_year,
        fields.description,
        fields.file,
    )
    .execute(&mut *conn)
    .await
    .context("updating the transparency document")?;
    Ok(())
}

/// Replace every field of a Transparency Document. The edit rule is checked
/// under the row lock before the stale check. A Published document purges,
/// and replacing its file copies the new PDF before the commit and withdraws
/// the old one after it.
///
/// # Errors
/// 422 as for [`create`], and `required` for a missing `description`; 404
/// `content_not_found`; 403 `content_not_editable`; 409 `stale_write`.
pub async fn update(
    state: &AppState,
    actor: &Actor,
    id: ContentId,
    input: TransparencyDocumentUpdate,
) -> Result<Outcome<TransparencyDocument>, ApiError> {
    let Some(description) = input.description else {
        return Err(ApiError::Validation(vec![invalid(
            "description",
            "required",
        )]));
    };
    let mut tx = state.db.begin().await.context("starting transaction")?;
    let fields = validated(
        &mut tx,
        &input.title,
        &input.document_type,
        input.fiscal_year,
        description,
        input.file_asset_id,
    )
    .await?;
    let item = lock_item(&mut tx, id, Some(KIND)).await?;
    workflow::can_edit(actor, &item.state())?;
    item.check_fresh(input.updated_at)?;
    let before = sqlx::query!(
        "SELECT document_type, fiscal_year, description, file_asset_id
         FROM transparency_documents WHERE item_id = $1",
        id.0
    )
    .fetch_one(&mut *tx)
    .await
    .context("reading the transparency document")?;
    let changes = audit::diff(
        &Tracked {
            title: &item.title,
            document_type: DocumentType::from_db(&before.document_type)?,
            fiscal_year: before.fiscal_year,
            description: before.description.as_deref(),
            file_asset_id: before.file_asset_id,
        },
        &fields.tracked(),
    );
    if changes.is_empty() {
        let value = detail(&mut tx, actor, id).await?;
        return writes::unchanged(tx, value).await;
    }
    store(&mut tx, id, &fields).await?;
    audit::record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor.id),
            action: AuditAction::Update,
            object_type: KIND.as_str(),
            object_id: id.0.to_string(),
            summary: format!("Updated transparency document {}", fields.title),
            changes,
            residents: &[],
        },
    )
    .await?;
    let published = item.status == ContentStatus::Published;
    let purge_job = if published {
        Some(enqueue_purge(&mut tx).await?)
    } else {
        None
    };
    let replaced = published && before.file_asset_id != fields.file;
    if replaced {
        publish_file(state, &mut tx, fields.file).await?;
        enqueue_withdrawal(&mut tx, before.file_asset_id).await?;
    }
    let value = detail(&mut tx, actor, id).await?;
    if let Err(error) = tx.commit().await {
        if replaced {
            withdraw_file(state, fields.file).await;
        }
        return Err(error.into());
    }
    if replaced {
        withdraw_queued_file(state, before.file_asset_id).await;
    }
    Ok(Outcome::Changed { value, purge_job })
}

/// The file of a Transparency Document, for the transitions and the delete
/// to copy or withdraw.
///
/// # Errors
/// Fails when the item has no document row.
pub async fn file_of(conn: &mut PgConnection, id: ContentId) -> Result<Uuid, ApiError> {
    Ok(sqlx::query_scalar!(
        "SELECT file_asset_id FROM transparency_documents WHERE item_id = $1",
        id.0
    )
    .fetch_one(conn)
    .await
    .context("reading the file of the transparency document")?)
}

/// Make the PDF `asset` public, as the last step before the transaction that
/// publishes a document commits. The asset's row lock is held until then
/// ([`media::lock_asset`]). When the commit fails the caller calls
/// [`withdraw_file`].
///
/// # Errors
/// 500 when storage fails; the transaction is then dropped, not committed.
pub async fn publish_file(
    state: &AppState,
    conn: &mut PgConnection,
    asset: Uuid,
) -> Result<(), ApiError> {
    media::lock_asset(conn, asset).await?;
    media::publish_document(state, asset).await?;
    Ok(())
}

/// How long a queued withdrawal waits, so that the direct call that follows the
/// commit goes first.
const WITHDRAWAL_DELAY: Duration = Duration::seconds(30);

/// Queue the withdrawal of `asset` in the transaction of the change that makes
/// its public copy unneeded, so the withdrawal happens even when the request is
/// cut off after the commit. The caller then calls [`withdraw_queued_file`].
///
/// # Errors
/// 500 when the insert fails.
pub async fn enqueue_withdrawal(conn: &mut PgConnection, asset: Uuid) -> Result<(), ApiError> {
    jobs::enqueue(
        conn,
        Job::WithdrawDocument { asset_id: asset },
        OffsetDateTime::now_utc() + WITHDRAWAL_DELAY,
    )
    .await?;
    Ok(())
}

/// Withdraw the public copy of `asset` at once, after the change committed with
/// its [`enqueue_withdrawal`]. A failure is only logged: the job retries it.
pub async fn withdraw_queued_file(state: &AppState, asset: Uuid) {
    if let Err(error) = media::withdraw_document(state, asset).await {
        tracing::warn!(
            %asset,
            error = ?error,
            "could not withdraw a public pdf; the queued job will retry"
        );
    }
}

/// Withdraw the public copy of `asset` once no Published document needs it,
/// after the failed commit of a publish or a file replacement, which leaves no
/// transaction to queue a job in. A failure is not answered: the withdrawal is
/// queued as a job, which retries it. When even that fails, it is logged, and
/// the next sweep of orphaned files removes the copy as a last resort.
pub async fn withdraw_file(state: &AppState, asset: Uuid) {
    let Err(error) = media::withdraw_document(state, asset).await else {
        return;
    };
    match queue_withdrawal(&state.db, asset).await {
        Ok(()) => tracing::warn!(
            %asset,
            error = ?error,
            "could not withdraw a public pdf; queued a job to retry"
        ),
        Err(enqueue_error) => tracing::error!(
            %asset,
            error = ?error,
            enqueue_error = ?enqueue_error,
            "could not withdraw a public pdf or queue a retry; the sweep will"
        ),
    }
}

async fn queue_withdrawal(db: &PgPool, asset: Uuid) -> anyhow::Result<()> {
    let mut conn = db.acquire().await.context("acquiring a connection")?;
    jobs::enqueue(
        &mut conn,
        Job::WithdrawDocument { asset_id: asset },
        OffsetDateTime::now_utc(),
    )
    .await?;
    Ok(())
}

/// A page of Published documents, newest fiscal year first and the newest
/// publication first within a year. `types` and `year` are optional filters.
/// The route checks for the Village first ([`writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public_list(
    db: &PgPool,
    types: Option<&[DocumentType]>,
    year: Option<i16>,
    page: i64,
) -> Result<PublicDocumentPage, ApiError> {
    let types: Option<Vec<String>> =
        types.map(|types| types.iter().map(|kind| kind.as_str().to_owned()).collect());
    let offset = (page - 1).saturating_mul(PUBLIC_PAGE);
    let rows = sqlx::query!(
        r#"SELECT c.title, c.first_published_at AS "published_at!",
                  d.document_type, d.fiscal_year, d.description,
                  a.bytes, a.sha256
           FROM content_items c
           JOIN transparency_documents d ON d.item_id = c.id
           JOIN media_assets a ON a.id = d.file_asset_id
           WHERE c.kind = 'transparency_document' AND c.status = 'published'
             AND ($1::text[] IS NULL OR d.document_type = ANY($1))
             AND ($2::smallint IS NULL OR d.fiscal_year = $2)
           ORDER BY d.fiscal_year DESC, c.first_published_at DESC, c.id DESC
           LIMIT $3 OFFSET $4"#,
        types.as_deref(),
        year,
        PUBLIC_PAGE,
        offset,
    )
    .fetch_all(db)
    .await
    .context("listing public documents")?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!"
           FROM content_items c JOIN transparency_documents d ON d.item_id = c.id
           WHERE c.kind = 'transparency_document' AND c.status = 'published'
             AND ($1::text[] IS NULL OR d.document_type = ANY($1))
             AND ($2::smallint IS NULL OR d.fiscal_year = $2)"#,
        types.as_deref(),
        year,
    )
    .fetch_one(db)
    .await
    .context("counting public documents")?;
    let years = sqlx::query_scalar!(
        r#"SELECT DISTINCT d.fiscal_year AS "year!"
           FROM content_items c JOIN transparency_documents d ON d.item_id = c.id
           WHERE c.kind = 'transparency_document' AND c.status = 'published'
             AND ($1::text[] IS NULL OR d.document_type = ANY($1))
           ORDER BY 1 DESC"#,
        types.as_deref(),
    )
    .fetch_all(db)
    .await
    .context("listing the fiscal years of public documents")?;
    let items = rows
        .into_iter()
        .map(|row| {
            let slug = slugify(&row.title);
            let slug = if slug.is_empty() {
                NAME_FALLBACK
            } else {
                &slug
            };
            Ok(PublicDocument {
                title: row.title,
                document_type: DocumentType::from_db(&row.document_type)?,
                fiscal_year: row.fiscal_year,
                description: row.description,
                file: PublicDocumentFile {
                    url: variant_url(&document_public_path(&media::hex(&row.sha256))),
                    bytes: row.bytes,
                    name: format!("{slug}.pdf"),
                },
                published_at: row.published_at,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(PublicDocumentPage {
        items,
        total,
        years,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_round_trip() {
        for kind in DocumentType::ALL {
            assert_eq!(DocumentType::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(DocumentType::parse("memo"), None);
    }

    #[test]
    fn years_are_2000_to_2100() {
        assert_eq!(parse_year("year", " 2027 ").unwrap(), 2027);
        for bad in ["1999", "2101", "abc", "", "20.5", "99999"] {
            assert!(parse_year("year", bad).is_err(), "{bad}");
        }
    }
}
