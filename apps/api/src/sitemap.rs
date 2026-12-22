//! The public sitemap (D-19): the addresses of the Published items that have
//! a detail page, for search engines.

use anyhow::Context;
use serde::Serialize;
use sqlx::PgPool;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::{
    ApiError,
    content::{ContentKind, announcements},
    village,
};

/// The most entries one sitemap holds.
pub const LIMIT: i64 = 5000;

/// The kinds with a public detail page.
const KINDS: [ContentKind; 5] = [
    ContentKind::NewsPost,
    ContentKind::Page,
    ContentKind::Album,
    ContentKind::Event,
    ContentKind::Announcement,
];

/// One item with a detail page.
#[derive(Debug, Serialize, ToSchema)]
pub struct SitemapEntry {
    pub kind: ContentKind,
    pub slug: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub updated_at: OffsetDateTime,
}

/// Every entry of the sitemap.
#[derive(Debug, Serialize, ToSchema)]
pub struct PublicSitemap {
    pub entries: Vec<SitemapEntry>,
}

/// The Published items with a detail page (Announcements only while in
/// effect, D-26), by last change across kinds, newest first, at most
/// [`LIMIT`], so the cut drops the oldest (D-19). The route checks for the Village first
/// ([`crate::writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public(db: &PgPool, now: OffsetDateTime) -> Result<PublicSitemap, ApiError> {
    let today = announcements::today(village::time_zone(db).await?, now);
    let kinds: Vec<String> = KINDS.iter().map(|kind| kind.as_str().to_owned()).collect();
    let rows = sqlx::query!(
        r#"SELECT c.kind, c.slug AS "slug!", c.updated_at
           FROM content_items c
           LEFT JOIN announcements a ON a.item_id = c.id
           WHERE c.status = 'published' AND c.kind = ANY($1) AND c.slug IS NOT NULL
             AND (c.kind <> 'announcement' OR (a.starts_on <= $2 AND a.ends_on >= $2))
           ORDER BY c.updated_at DESC, c.id DESC
           LIMIT $3"#,
        &kinds,
        today,
        LIMIT,
    )
    .fetch_all(db)
    .await
    .context("reading the sitemap")?;
    let entries = rows
        .into_iter()
        .map(|row| {
            Ok(SitemapEntry {
                kind: ContentKind::parse(&row.kind)
                    .with_context(|| format!("unknown stored content kind {}", row.kind))?,
                slug: row.slug,
                updated_at: row.updated_at,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(PublicSitemap { entries })
}
