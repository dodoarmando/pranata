//! Public search over Published content (D-18): News Posts, Pages,
//! Announcements in effect (D-26), Events and Transparency Documents. Words
//! match `content_items.search_text` through PostgreSQL's `simple` text search
//! configuration with accents folded (`pranata_unaccent`); a title that
//! resembles the query by trigram similarity matches too, for typos. Both
//! arms are written so that PostgreSQL can answer them from an index
//! (`content_items_search`, `content_items_title_trgm`).

use anyhow::Context;
use serde::Serialize;
use sqlx::PgPool;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;

use crate::{
    ApiError,
    content::{ContentKind, announcements, excerpt, iso_date_opt},
    media::{self, document_public_path, variant_url},
    village,
    writes::invalid,
};

/// Hits per page.
pub const PAGE: i64 = 10;
const QUERY_MIN: usize = 2;
const QUERY_MAX: usize = 100;
const EXCERPT_MAX: usize = 200;
/// How many words before the first matching word an excerpt starts.
const LEAD_WORDS: usize = 5;
/// The least word similarity that counts as a typo of a title.
const SIMILARITY_MIN: f32 = 0.5;

/// The kinds the search covers.
pub const KINDS: [ContentKind; 5] = [
    ContentKind::NewsPost,
    ContentKind::Page,
    ContentKind::Announcement,
    ContentKind::Event,
    ContentKind::TransparencyDocument,
];

/// One search result.
#[derive(Debug, Serialize, ToSchema)]
pub struct SearchHit {
    pub kind: ContentKind,
    pub title: String,
    /// The address of the detail page; none for Transparency Documents.
    pub slug: Option<String>,
    /// The PDF of a Transparency Document.
    pub file_url: Option<String>,
    /// About 200 characters of the text, around the first word of the query
    /// that appears in it.
    pub excerpt: String,
    /// The first publication, the Event's start day or the Announcement's
    /// start day, in the Village's time zone.
    #[serde(serialize_with = "iso_date_opt")]
    #[schema(value_type = Option<String>, format = Date)]
    pub date: Option<Date>,
}

/// A page of results.
#[derive(Debug, Serialize, ToSchema)]
pub struct SearchPage {
    pub items: Vec<SearchHit>,
    /// Hits across pages.
    pub total: i64,
}

/// The query text trimmed, 2 to 100 characters. A NUL counts as a space:
/// PostgreSQL refuses one in a text.
///
/// # Errors
/// A `query_length` error on `q` for anything else.
pub fn validated_query(q: Option<&str>) -> Result<String, crate::FieldError> {
    let q = q.unwrap_or_default().replace('\0', " ").trim().to_owned();
    if (QUERY_MIN..=QUERY_MAX).contains(&q.chars().count()) {
        Ok(q)
    } else {
        Err(invalid("q", "query_length"))
    }
}

/// The words of a folded query worth looking for in a text: no operators, no
/// negated words, no punctuation.
fn terms(folded_query: &str) -> Vec<String> {
    folded_query
        .split_whitespace()
        .filter(|word| !word.starts_with('-'))
        .map(|word| {
            word.chars()
                .filter(|c| c.is_alphanumeric())
                .collect::<String>()
        })
        .filter(|word| word.chars().count() >= QUERY_MIN)
        .collect()
}

/// [`EXCERPT_MAX`] characters of `text` from a few words before the first word
/// that contains one of `terms`, or from the start. `folded` is `text` folded
/// the way the query is, so the two split into the same words.
fn excerpt_around(text: &str, folded: &str, terms: &[String]) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let folded: Vec<&str> = folded.split_whitespace().collect();
    let first = (words.len() == folded.len())
        .then(|| {
            folded
                .iter()
                .position(|word| terms.iter().any(|term| word.contains(term.as_str())))
        })
        .flatten()
        .unwrap_or(0);
    let start = first.saturating_sub(LEAD_WORDS);
    let tail = words[start..].join(" ");
    if start == 0 {
        excerpt(&tail, EXCERPT_MAX)
    } else {
        format!("…{}", excerpt(&tail, EXCERPT_MAX - 1))
    }
}

/// The Published items matching `q`, best first. The route checks for the
/// Village first ([`crate::writes::ensure_village`]).
///
/// # Errors
/// Fails when reading fails.
pub async fn public(
    db: &PgPool,
    q: &str,
    kind: Option<ContentKind>,
    page: i64,
    now: OffsetDateTime,
) -> Result<SearchPage, ApiError> {
    let zone = village::time_zone(db).await?;
    let today = announcements::today(zone, now);
    let kinds: Vec<String> = kind
        .map_or_else(|| KINDS.to_vec(), |kind| vec![kind])
        .into_iter()
        .map(|kind| kind.as_str().to_owned())
        .collect();
    let offset = (page - 1).saturating_mul(PAGE);
    // One read transaction, so the threshold that `%>` reads applies to both
    // queries (`set_config(…, true)` lasts until the transaction ends).
    let mut tx = db
        .begin()
        .await
        .context("starting the search transaction")?;
    sqlx::query!(
        r#"SELECT set_config('pg_trgm.word_similarity_threshold', $1, true) AS "set!""#,
        SIMILARITY_MIN.to_string(),
    )
    .fetch_one(&mut *tx)
    .await
    .context("setting the typo threshold")?;
    let rows = sqlx::query!(
        r#"SELECT c.kind, c.title, c.slug, c.search_text,
                  pranata_unaccent(lower(c.search_text)) AS "folded!",
                  pranata_unaccent(lower($3::text)) AS "folded_query!",
                  c.first_published_at AS "first_published_at!",
                  a.starts_on AS "starts_on?", e.starts_at AS "starts_at?",
                  m.sha256 AS "sha256?"
           FROM content_items c
           LEFT JOIN announcements a ON a.item_id = c.id
           LEFT JOIN events e ON e.item_id = c.id
           LEFT JOIN transparency_documents d ON d.item_id = c.id
           LEFT JOIN media_assets m ON m.id = d.file_asset_id
           WHERE c.status = 'published' AND c.kind = ANY($1)
             AND (c.kind <> 'announcement' OR (a.starts_on <= $2 AND a.ends_on >= $2))
             AND (to_tsvector('simple', pranata_unaccent(c.search_text))
                      @@ websearch_to_tsquery('simple', pranata_unaccent($3))
                  OR pranata_unaccent(lower(c.title)) %> pranata_unaccent(lower($3)))
           ORDER BY ts_rank(to_tsvector('simple', pranata_unaccent(c.search_text)),
                            websearch_to_tsquery('simple', pranata_unaccent($3)))
                    + word_similarity(pranata_unaccent(lower($3)), pranata_unaccent(lower(c.title))) DESC,
                    c.published_at DESC, c.id DESC
           LIMIT $4 OFFSET $5"#,
        &kinds,
        today,
        q,
        PAGE,
        offset,
    )
    .fetch_all(&mut *tx)
    .await
    .context("searching content")?;
    let total = sqlx::query_scalar!(
        r#"SELECT count(*) AS "total!"
           FROM content_items c
           LEFT JOIN announcements a ON a.item_id = c.id
           WHERE c.status = 'published' AND c.kind = ANY($1)
             AND (c.kind <> 'announcement' OR (a.starts_on <= $2 AND a.ends_on >= $2))
             AND (to_tsvector('simple', pranata_unaccent(c.search_text))
                      @@ websearch_to_tsquery('simple', pranata_unaccent($3))
                  OR pranata_unaccent(lower(c.title)) %> pranata_unaccent(lower($3)))"#,
        &kinds,
        today,
        q,
    )
    .fetch_one(&mut *tx)
    .await
    .context("counting search hits")?;
    tx.commit().await.context("ending the search transaction")?;
    let items = rows
        .into_iter()
        .map(|row| {
            let kind = ContentKind::parse(&row.kind)
                .with_context(|| format!("unknown stored content kind {}", row.kind))?;
            let terms = terms(&row.folded_query);
            let date = match kind {
                ContentKind::Announcement => row.starts_on,
                ContentKind::Event => row.starts_at.map(|at| announcements::today(zone, at)),
                _ => Some(announcements::today(zone, row.first_published_at)),
            };
            Ok(SearchHit {
                kind,
                title: row.title,
                slug: row.slug,
                file_url: row
                    .sha256
                    .map(|sha| variant_url(&document_public_path(&media::hex(&sha)))),
                excerpt: excerpt_around(&row.search_text, &row.folded, &terms),
                date,
            })
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(SearchPage { items, total })
}
