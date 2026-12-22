//! Uploaded media: private originals, public WebP variants (D-15, D-16).
//!
//! Layout under the media directory:
//! - `originals/{hex[0..2]}/{hex}.{ext}`: private, never served; images are
//!   re-encoded without metadata once processed.
//! - `public/{hex[0..2]}/{hex}-{width}.webp`: served by Caddy at
//!   `/media/{hex[0..2]}/{hex}-{width}.webp`.
//! - `public/{hex[0..2]}/{hex}.pdf`: a copy of a PDF original, served at
//!   `/media/{hex[0..2]}/{hex}.pdf` only while a Published Transparency
//!   Document references the asset (see [`publish_document`] and
//!   [`withdraw_document`]).
//!
//! `hex` is the SHA-256 of the uploaded bytes.
//!
//! Known limit: public files are served as immutable, so a client or proxy
//! that cached the URL of a PDF keeps its copy after the PDF is withdrawn.

pub mod pipeline;
pub mod storage;
pub mod upload;

use std::{collections::HashMap, fmt::Write};

use anyhow::{Context, Result, anyhow};
use bytes::Bytes;
use serde::Serialize;
use sqlx::PgPool;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use crate::{ApiError, AppState};
pub use pipeline::Format;
pub use storage::{LocalStorage, Storage, StoredFile};

/// Routes for the admin media library.
#[must_use]
pub fn router() -> OpenApiRouter<AppState> {
    upload::router()
}

/// One public WebP rendition of an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaVariant {
    pub width: i32,
    /// Site-relative URL, `/media/{hex[0..2]}/{hex}-{width}.webp`.
    pub url: String,
}

/// An uploaded file as the admin API reports it.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct MediaAsset {
    pub id: Uuid,
    /// `image` or `document`.
    pub kind: String,
    /// `pending` while the image job has not run, then `ready` or `failed`.
    pub status: String,
    /// Width after the EXIF orientation is applied; unknown while `pending`.
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// Public renditions, narrowest first; empty until `ready`, and always
    /// empty for documents.
    pub variants: Vec<MediaVariant>,
}

/// An image as public responses embed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct MediaRef {
    pub id: Uuid,
    pub alt: Option<String>,
    pub variants: Vec<MediaVariant>,
}

/// Lower-case hexadecimal text of `bytes`.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// Storage path of an original.
#[must_use]
pub fn original_path(hex: &str, format: Format) -> String {
    format!("originals/{}/{hex}.{}", &hex[..2], format.extension())
}

/// Storage path of a public variant.
#[must_use]
pub fn variant_path(hex: &str, width: u32) -> String {
    format!("public/{}/{hex}-{width}.webp", &hex[..2])
}

/// Storage path of the public copy of a PDF.
#[must_use]
pub fn document_public_path(hex: &str) -> String {
    format!("public/{}/{hex}.pdf", &hex[..2])
}

/// The URL a variant is served at, from its storage path.
#[must_use]
pub fn variant_url(path: &str) -> String {
    format!("/media/{}", path.strip_prefix("public/").unwrap_or(path))
}

/// Load an asset with its variants.
///
/// # Errors
/// Fails when a query fails.
pub async fn load(db: &PgPool, id: Uuid) -> Result<Option<MediaAsset>> {
    let Some(row) = sqlx::query!(
        "SELECT id, kind, status, width, height FROM media_assets WHERE id = $1",
        id
    )
    .fetch_optional(db)
    .await
    .context("loading a media asset")?
    else {
        return Ok(None);
    };
    let variants = sqlx::query!(
        "SELECT width, path FROM media_variants WHERE asset_id = $1 ORDER BY width",
        id
    )
    .fetch_all(db)
    .await
    .context("loading media variants")?
    .into_iter()
    .map(|variant| MediaVariant {
        width: variant.width,
        url: variant_url(&variant.path),
    })
    .collect();
    Ok(Some(MediaAsset {
        id: row.id,
        kind: row.kind,
        status: row.status,
        width: row.width,
        height: row.height,
        variants,
    }))
}

/// Public references to the ready images among `ids`, in one query. Ids that
/// are unknown, not images, not ready or without variants are left out.
///
/// # Errors
/// Fails when the query fails.
pub async fn refs(db: &PgPool, ids: &[Uuid]) -> Result<HashMap<Uuid, MediaRef>> {
    let rows = sqlx::query!(
        "SELECT a.id, v.width, v.path
         FROM media_assets a
         JOIN media_variants v ON v.asset_id = a.id
         WHERE a.id = ANY($1) AND a.kind = 'image' AND a.status = 'ready'
         ORDER BY a.id, v.width",
        ids
    )
    .fetch_all(db)
    .await
    .context("loading media references")?;
    let mut refs: HashMap<Uuid, MediaRef> = HashMap::new();
    for row in rows {
        refs.entry(row.id)
            .or_insert_with(|| MediaRef {
                id: row.id,
                alt: None,
                variants: Vec::new(),
            })
            .variants
            .push(MediaVariant {
                width: row.width,
                url: variant_url(&row.path),
            });
    }
    Ok(refs)
}

/// Take the row lock that serialises the public copy of a document asset: held
/// from [`publish_document`] until the publishing transaction ends, it makes a
/// concurrent [`withdraw_document`] wait and then see the new Published
/// reference, so it never deletes a copy that is about to be needed.
///
/// # Errors
/// Fails when the query fails.
pub async fn lock_asset(conn: &mut sqlx::PgConnection, asset_id: Uuid) -> Result<()> {
    sqlx::query_scalar!(
        "SELECT id FROM media_assets WHERE id = $1 FOR NO KEY UPDATE",
        asset_id
    )
    .fetch_optional(conn)
    .await
    .context("locking the media asset")?;
    Ok(())
}

/// Copy the original of a PDF asset to its public path, replacing a copy that
/// is already there, and answer the URL it is served at. It runs before the
/// publishing transaction commits, with [`lock_asset`] held; when the commit
/// fails the caller calls [`withdraw_document`], which keeps the copy while
/// another Published document uses the asset.
///
/// # Errors
/// Fails when the asset is not a document or storage fails.
pub async fn publish_document(state: &AppState, asset_id: Uuid) -> Result<String> {
    let sha256 = sqlx::query_scalar!(
        "SELECT sha256 FROM media_assets WHERE id = $1 AND kind = 'document'",
        asset_id
    )
    .fetch_optional(&state.db)
    .await
    .context("loading the document asset")?
    .ok_or_else(|| anyhow!("document asset {asset_id} does not exist"))?;
    let hex = hex(&sha256);
    let original = state.storage.get(&original_path(&hex, Format::Pdf)).await?;
    // Always written, so the file is fresh for the orphan sweep's grace period.
    let path = document_public_path(&hex);
    state.storage.put(&path, original).await?;
    Ok(variant_url(&path))
}

/// Delete the public copy of a PDF asset when no Published Transparency
/// Document references it any more. It runs after an unpublish, a delete or a
/// file replacement commits, and under the asset's row lock, so it cannot race
/// a publish that is about to need the copy.
///
/// # Errors
/// Fails when a query or the deletion fails.
pub async fn withdraw_document(state: &AppState, asset_id: Uuid) -> Result<()> {
    let mut tx = state.db.begin().await.context("starting a transaction")?;
    let Some(sha256) = sqlx::query_scalar!(
        "SELECT sha256 FROM media_assets WHERE id = $1 FOR NO KEY UPDATE",
        asset_id
    )
    .fetch_optional(&mut *tx)
    .await
    .context("locking the document asset")?
    else {
        return Ok(());
    };
    let in_use = document_in_use(&mut tx, asset_id).await?;
    if !in_use {
        state
            .storage
            .delete(&document_public_path(&hex(&sha256)))
            .await?;
    }
    tx.commit().await.context("ending the withdrawal")?;
    Ok(())
}

/// Files this old, with no asset row, are not an upload in flight.
const ORPHAN_GRACE: time::Duration = time::Duration::hours(1);

/// The `SweepOrphanFiles` job: delete files under `originals/` and `public/`
/// that are older than an hour and whose hex name has no `media_assets` row,
/// the raw uploads of images that failed for good, public PDFs that no
/// Published document uses, and temporary files of that age, which a crash left
/// behind. An upload writes its file inside the transaction
/// that inserts the row, so the grace period keeps the sweep away from rows
/// that are not committed yet.
///
/// # Errors
/// Fails when listing, a query or a deletion fails; the job is retried.
pub async fn sweep_orphans(state: &AppState) -> Result<()> {
    let cutoff = time::OffsetDateTime::now_utc() - ORPHAN_GRACE;
    let mut old = Vec::new();
    for prefix in ["originals", "public"] {
        for file in state.storage.list(prefix).await? {
            if file.modified >= cutoff {
                continue;
            }
            if let Some(name) = owner_hex(&file.path) {
                old.push((name.to_owned(), file.path));
            } else if storage::is_temp_file(&file.path) {
                // Its name is never used twice, so nothing to check again.
                tracing::info!(path = %file.path, "deleting a temporary file left behind");
                state.storage.delete(&file.path).await?;
            }
        }
    }
    for (hex, path) in old {
        if is_public_pdf(&path) {
            // Decided under the asset's lock, like a withdrawal: a snapshot
            // could miss a document that publishes after it was taken.
            sweep_public_pdf(state, &hex, &path).await?;
        } else if still_orphaned(state, &hex, &path, cutoff).await? {
            tracing::info!(%path, "deleting an orphaned media file");
            state.storage.delete(&path).await?;
        } else if path.starts_with("originals/") {
            sweep_failed_raw(state, &hex, &path, cutoff).await?;
        }
    }
    Ok(())
}

/// Decide again, right before a deletion, whether a candidate is still an
/// orphan: the listing is stale by now, and an identical upload since then has
/// the same path. The file must still be older than the cutoff (a gone file
/// needs no deletion) and no asset may own its hex.
async fn still_orphaned(
    state: &AppState,
    hex: &str,
    path: &str,
    cutoff: time::OffsetDateTime,
) -> Result<bool> {
    let Some(modified) = state.storage.modified(path).await? else {
        return Ok(false);
    };
    if modified >= cutoff {
        return Ok(false);
    }
    let owned = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM media_assets WHERE sha256 = decode($1, 'hex')) AS "owned!""#,
        hex
    )
    .fetch_one(&state.db)
    .await
    .context("looking up the owner of a stored file")?;
    Ok(!owned)
}

/// Delete the original of an image that failed for good: it was never
/// re-encoded, so it still carries the upload's metadata, and a re-upload
/// brings the bytes again. An identical re-upload rewrites this file and sets
/// the asset back to `pending` while it holds the row lock, so both the status
/// and the file's age are read under that lock: after waiting for a re-upload,
/// the query no longer finds a `failed` row.
async fn sweep_failed_raw(
    state: &AppState,
    hex: &str,
    path: &str,
    cutoff: time::OffsetDateTime,
) -> Result<()> {
    let mut tx = state.db.begin().await.context("starting a transaction")?;
    let failed = sqlx::query_scalar!(
        "SELECT id FROM media_assets
         WHERE sha256 = decode($1, 'hex') AND kind = 'image' AND status = 'failed'
         FOR NO KEY UPDATE",
        hex
    )
    .fetch_optional(&mut *tx)
    .await
    .context("locking the failed owner of an original")?;
    if failed.is_none() {
        return Ok(());
    }
    let Some(modified) = state.storage.modified(path).await? else {
        return Ok(());
    };
    if modified >= cutoff {
        return Ok(());
    }
    tracing::info!(%path, "deleting the raw upload of a failed image");
    state.storage.delete(path).await?;
    tx.commit()
        .await
        .context("ending the sweep of a raw upload")?;
    Ok(())
}

/// Delete a stale public PDF unless a Published document references its
/// asset, checked under the asset's row lock as [`withdraw_document`] does.
/// A file with no asset row at all is an orphan and goes without a lock.
async fn sweep_public_pdf(state: &AppState, hex: &str, path: &str) -> Result<()> {
    let mut tx = state.db.begin().await.context("starting a transaction")?;
    let asset = sqlx::query_scalar!(
        "SELECT id FROM media_assets WHERE encode(sha256, 'hex') = $1 FOR NO KEY UPDATE",
        hex
    )
    .fetch_optional(&mut *tx)
    .await
    .context("locking the owner of a public pdf")?;
    if let Some(asset) = asset
        && document_in_use(&mut tx, asset).await?
    {
        return Ok(());
    }
    tracing::info!(%path, "deleting a public pdf no Published document uses");
    state.storage.delete(path).await?;
    tx.commit().await.context("ending the sweep of a pdf")?;
    Ok(())
}

/// Whether a Published Transparency Document references the asset.
async fn document_in_use(conn: &mut sqlx::PgConnection, asset_id: Uuid) -> Result<bool> {
    sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM transparency_documents d
               JOIN content_items c ON c.id = d.item_id
               WHERE d.file_asset_id = $1 AND c.status = 'published'
           ) AS "in_use!""#,
        asset_id
    )
    .fetch_one(conn)
    .await
    .context("looking for Published documents of the asset")
}

fn is_public_pdf(path: &str) -> bool {
    path.starts_with("public/")
        && std::path::Path::new(path)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

/// The SHA-256 hex a stored path belongs to: `{hex}.{ext}` or
/// `{hex}-{width}.webp`. Other names (temporary files) belong to no one.
fn owner_hex(path: &str) -> Option<&str> {
    let name = path.rsplit('/').next()?;
    let hex = name.get(..64)?;
    let rest = &name[64..];
    (hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && rest.starts_with(['.', '-']))
        .then_some(hex)
}

/// Mark a pending asset `failed`, in the caller's transaction.
///
/// # Errors
/// Fails when the update fails.
pub async fn mark_failed(conn: &mut sqlx::PgConnection, asset_id: Uuid) -> Result<()> {
    sqlx::query!(
        "UPDATE media_assets SET status = 'failed' WHERE id = $1 AND status = 'pending'",
        asset_id
    )
    .execute(conn)
    .await
    .context("marking the asset failed")?;
    Ok(())
}

/// The `ProcessImage` job: replace the raw upload with a metadata-free
/// original, write the public variants and mark the asset ready. A file the
/// pipeline rejects marks the asset `failed` without retrying and deletes the
/// raw upload, which is not metadata-free; storage and
/// database errors are returned so the job is retried.
///
/// # Errors
/// Fails when the asset is missing or storage, the database or the encoder
/// fail.
pub async fn process_asset(state: &AppState, asset_id: Uuid) -> Result<()> {
    let asset = sqlx::query!(
        "SELECT sha256, mime, status FROM media_assets WHERE id = $1 AND kind = 'image'",
        asset_id
    )
    .fetch_optional(&state.db)
    .await
    .context("loading the asset to process")?
    .ok_or_else(|| anyhow!("image asset {asset_id} does not exist"))?;
    if asset.status != "pending" {
        return Ok(());
    }
    let format = Format::from_mime(&asset.mime)
        .filter(|format| format.is_image())
        .ok_or_else(|| anyhow!("asset {asset_id} has the non-image type {}", asset.mime))?;
    let hex = hex(&asset.sha256);
    let original_key = original_path(&hex, format);
    let raw: Bytes = state.storage.get(&original_key).await?;

    let processed = tokio::task::spawn_blocking(move || pipeline::process_image(&raw))
        .await
        .context("image processing task")?;
    let processed = match processed {
        Ok(processed) => processed,
        Err(ApiError::Internal(error)) => return Err(error),
        Err(rejected) => {
            tracing::warn!(%asset_id, error = %rejected, "image rejected by the pipeline");
            // The raw upload may carry GPS and other metadata. A re-upload
            // brings its bytes again, so nothing needs keeping. Deleting first
            // means a crash here retries the job, which then fails to read the
            // original and ends `failed` after its attempts.
            state.storage.delete(&original_key).await?;
            sqlx::query!(
                "UPDATE media_assets SET status = 'failed' WHERE id = $1 AND status = 'pending'",
                asset_id
            )
            .execute(&state.db)
            .await
            .context("marking the asset failed")?;
            return Ok(());
        }
    };

    state
        .storage
        .put(&original_key, Bytes::from(processed.original))
        .await?;
    let mut stored = Vec::with_capacity(processed.variants.len());
    for variant in processed.variants {
        let path = variant_path(&hex, variant.width);
        let size = i64::try_from(variant.webp.len()).context("variant size")?;
        state.storage.put(&path, Bytes::from(variant.webp)).await?;
        stored.push((i32::try_from(variant.width)?, path, size));
    }

    // The status moves first, and only from `pending`: an asset that failed
    // or changed while this ran is left alone. The files written above stay,
    // since they are named by the content and a later run writes the same
    // bytes again.
    let mut tx = state.db.begin().await.context("starting a transaction")?;
    let ready = sqlx::query!(
        "UPDATE media_assets SET status = 'ready', width = $2, height = $3
         WHERE id = $1 AND status = 'pending'",
        asset_id,
        i32::try_from(processed.width)?,
        i32::try_from(processed.height)?,
    )
    .execute(&mut *tx)
    .await
    .context("marking the asset ready")?;
    if ready.rows_affected() == 0 {
        tracing::warn!(%asset_id, "asset was no longer pending, keeping its status");
        return Ok(());
    }
    for (width, path, size) in stored {
        sqlx::query!(
            "INSERT INTO media_variants (asset_id, width, path, bytes) VALUES ($1, $2, $3, $4)
             ON CONFLICT (asset_id, width) DO UPDATE SET path = EXCLUDED.path, bytes = EXCLUDED.bytes",
            asset_id,
            width,
            path,
            size,
        )
        .execute(&mut *tx)
        .await
        .context("recording a variant")?;
    }
    tx.commit()
        .await
        .context("committing the processed asset")?;
    Ok(())
}
