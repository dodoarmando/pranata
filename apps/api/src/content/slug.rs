//! Slugs (D-25): fixed on an item's first publish, changed only on purpose,
//! and the old ones kept as redirects. Each Slugged kind has its own namespace.

use std::collections::HashSet;

use anyhow::Context;
use sqlx::{Connection, PgConnection, PgPool};

use super::ContentKind;
use crate::{ApiError, ids::ContentId, writes::invalid};

/// The longest Slug.
pub const SLUG_MAX: usize = 80;
/// Candidates checked per query while looking for a free Slug.
const CANDIDATES_PER_QUERY: usize = 20;
const UNIQUE_INDEX: &str = "content_items_slug";
/// How many times [`assign`] picks a Slug before it gives up.
const ASSIGN_ATTEMPTS: u32 = 5;

/// Where a public address leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved {
    /// The current Slug of a Published item.
    Current(ContentId),
    /// An old Slug of a Published item: answer with a redirect to `slug`.
    Moved { slug: String },
}

/// A title as a Slug: lower case, Latin letters folded to ASCII, every other
/// run of characters one `-`, at most [`SLUG_MAX`] characters. Empty when the
/// title has no letter or digit.
#[must_use]
pub fn slugify(title: &str) -> String {
    let mut slug = String::with_capacity(title.len());
    let mut pending_dash = false;
    let mut buffer = [0_u8; 4];
    for c in title.chars().flat_map(lower) {
        let piece: &str = match fold(c) {
            Some(ascii) => ascii,
            None if c.is_ascii_alphanumeric() => c.encode_utf8(&mut buffer),
            None => {
                pending_dash = true;
                continue;
            }
        };
        if pending_dash && !slug.is_empty() {
            slug.push('-');
        }
        pending_dash = false;
        slug.push_str(piece);
    }
    cut(slug)
}

/// Lower case, with the dotted capital I folded straight to `i` (its lower
/// case form carries a combining dot).
fn lower(c: char) -> impl Iterator<Item = char> {
    let c = if c == 'İ' { 'i' } else { c };
    c.to_lowercase()
}

/// The ASCII spelling of a lower-case Latin-1 or Latin Extended-A letter.
fn fold(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ð' | 'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĳ' => "ij",
        'ĵ' => "j",
        'ķ' | 'ĸ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŉ' | 'ŋ' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ſ' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' => "t",
        'þ' => "th",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => return None,
    })
}

/// At most [`SLUG_MAX`] characters, cut after a whole word when there is one.
/// The slug is ASCII, so byte offsets are character offsets.
fn cut(slug: String) -> String {
    if slug.len() <= SLUG_MAX {
        return slug;
    }
    let head = &slug[..SLUG_MAX];
    if slug.as_bytes()[SLUG_MAX] == b'-' {
        return head.to_owned();
    }
    match head.rfind('-') {
        Some(dash) => head[..dash].to_owned(),
        None => head.to_owned(),
    }
}

/// Whether `slug` has the stored form: lower-case ASCII letters and digits in
/// words joined by single dashes, at most [`SLUG_MAX`] characters.
#[must_use]
pub fn is_valid(slug: &str) -> bool {
    slug.len() <= SLUG_MAX
        && !slug.is_empty()
        && slug.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

/// The format check of a Slug typed by a User.
///
/// # Errors
/// 422 `validation_failed` (field `slug`, code `slug_invalid`).
pub fn check_format(slug: &str) -> Result<(), ApiError> {
    if is_valid(slug) {
        Ok(())
    } else {
        Err(ApiError::Validation(vec![invalid("slug", "slug_invalid")]))
    }
}

/// The `n`th candidate for `base`: `base`, then `base-2`, `base-3`, … each cut
/// so that it stays within [`SLUG_MAX`].
fn candidate(base: &str, n: usize) -> String {
    if n == 1 {
        return base.to_owned();
    }
    let suffix = format!("-{n}");
    let room = SLUG_MAX.saturating_sub(suffix.len());
    let head = if base.len() > room {
        &base[..room]
    } else {
        base
    };
    format!("{}{suffix}", head.trim_end_matches('-'))
}

/// The first candidate for `base` that is neither a current Slug nor a
/// redirect of `kind`.
async fn first_free(
    conn: &mut PgConnection,
    kind: ContentKind,
    base: &str,
) -> Result<String, ApiError> {
    let mut n = 1;
    loop {
        let candidates: Vec<String> = (n..n + CANDIDATES_PER_QUERY)
            .map(|i| candidate(base, i))
            .collect();
        let taken: HashSet<String> = sqlx::query_scalar!(
            r#"SELECT slug AS "slug!" FROM content_items WHERE kind = $1 AND slug = ANY($2)
               UNION
               SELECT slug FROM slug_redirects WHERE kind = $1 AND slug = ANY($2)"#,
            kind.as_str(),
            &candidates,
        )
        .fetch_all(&mut *conn)
        .await
        .context("looking for a free slug")?
        .into_iter()
        .collect();
        if let Some(free) = candidates.into_iter().find(|slug| !taken.contains(slug)) {
            return Ok(free);
        }
        n += CANDIDATES_PER_QUERY;
    }
}

fn is_slug_taken(error: &sqlx::Error) -> bool {
    error.as_database_error().is_some_and(|error| {
        error.is_unique_violation() && error.constraint() == Some(UNIQUE_INDEX)
    })
}

/// Fix the Slug of an item on its first publish: the first free of the
/// title's Slug (or the kind's fallback), `-2`, `-3`, … Runs in the publishing
/// transaction, under the item's row lock. Items published at the same
/// moment can pick the same Slug: each later one waits for the earlier to
/// commit, hits the unique index, and picks again from a savepoint, up to
/// [`ASSIGN_ATTEMPTS`] times (Review Focus 2).
///
/// # Errors
/// 404 `content_not_found` for a kind without Slugs; fails when a query
/// fails, or when every attempt finds its Slug taken.
pub async fn assign(
    conn: &mut PgConnection,
    kind: ContentKind,
    id: ContentId,
    title: &str,
) -> Result<String, ApiError> {
    let fallback = kind
        .slug_fallback()
        .ok_or(ApiError::NotFound("content_not_found"))?;
    let base = match slugify(title) {
        slug if slug.is_empty() => fallback.to_owned(),
        slug => slug,
    };
    let mut attempt = 1;
    loop {
        let slug = first_free(conn, kind, &base).await?;
        let mut savepoint = conn.begin().await.context("opening a savepoint")?;
        let result = sqlx::query!(
            "UPDATE content_items SET slug = $2 WHERE id = $1",
            id.0,
            slug
        )
        .execute(&mut *savepoint)
        .await;
        match result {
            Ok(_) => {
                savepoint
                    .commit()
                    .await
                    .context("releasing the savepoint")?;
                return Ok(slug);
            }
            Err(error) if attempt < ASSIGN_ATTEMPTS && is_slug_taken(&error) => {
                savepoint
                    .rollback()
                    .await
                    .context("rolling back to the savepoint")?;
                attempt += 1;
            }
            Err(error) => return Err(anyhow::Error::new(error).context("fixing the slug").into()),
        }
    }
}

/// Give a published item the Slug `new`. The old Slug becomes a redirect to
/// the item; taking back one of the item's own redirects removes it. Runs in
/// the caller's transaction, under the item's row lock.
///
/// # Errors
/// 422 `validation_failed` (field `slug`, code `slug_invalid`); 409
/// `slug_not_fixed` when the item was never published, `slug_taken` when
/// another item has `new` as its Slug or redirect.
pub async fn change(
    conn: &mut PgConnection,
    kind: ContentKind,
    id: ContentId,
    new: &str,
) -> Result<(), ApiError> {
    check_format(new)?;
    let current = sqlx::query_scalar!(
        "SELECT slug FROM content_items WHERE id = $1 AND kind = $2 FOR UPDATE",
        id.0,
        kind.as_str()
    )
    .fetch_optional(&mut *conn)
    .await
    .context("reading the slug")?
    .ok_or(ApiError::NotFound("content_not_found"))?
    .ok_or(ApiError::Conflict("slug_not_fixed"))?;
    if current == new {
        return Ok(());
    }
    let taken = sqlx::query_scalar!(
        r#"SELECT EXISTS (SELECT 1 FROM content_items WHERE kind = $1 AND slug = $2 AND id <> $3)
               OR EXISTS (SELECT 1 FROM slug_redirects
                          WHERE kind = $1 AND slug = $2 AND item_id <> $3) AS "taken!""#,
        kind.as_str(),
        new,
        id.0
    )
    .fetch_one(&mut *conn)
    .await
    .context("checking the slug")?;
    if taken {
        return Err(ApiError::Conflict("slug_taken"));
    }
    sqlx::query!(
        "DELETE FROM slug_redirects WHERE kind = $1 AND slug = $2 AND item_id = $3",
        kind.as_str(),
        new,
        id.0
    )
    .execute(&mut *conn)
    .await
    .context("taking back a redirect")?;
    sqlx::query!(
        "INSERT INTO slug_redirects (kind, slug, item_id) VALUES ($1, $2, $3)",
        kind.as_str(),
        current,
        id.0
    )
    .execute(&mut *conn)
    .await
    .context("keeping the old slug as a redirect")?;
    sqlx::query!(
        "UPDATE content_items SET slug = $2 WHERE id = $1",
        id.0,
        new
    )
    .execute(&mut *conn)
    .await
    .map_err(|error| {
        if is_slug_taken(&error) {
            ApiError::Conflict("slug_taken")
        } else {
            anyhow::Error::new(error)
                .context("changing the slug")
                .into()
        }
    })?;
    Ok(())
}

/// Where a public address of `kind` leads. Only Published items resolve.
///
/// # Errors
/// Fails when reading fails.
pub async fn resolve(
    db: &PgPool,
    kind: ContentKind,
    slug: &str,
) -> anyhow::Result<Option<Resolved>> {
    let current = sqlx::query_scalar!(
        r#"SELECT id AS "id: ContentId" FROM content_items
           WHERE kind = $1 AND slug = $2 AND status = 'published'"#,
        kind.as_str(),
        slug
    )
    .fetch_optional(db)
    .await
    .context("resolving a slug")?;
    if let Some(id) = current {
        return Ok(Some(Resolved::Current(id)));
    }
    let moved = sqlx::query_scalar!(
        r#"SELECT c.slug AS "slug!" FROM slug_redirects r
           JOIN content_items c ON c.id = r.item_id
           WHERE r.kind = $1 AND r.slug = $2 AND c.status = 'published' AND c.slug IS NOT NULL"#,
        kind.as_str(),
        slug
    )
    .fetch_optional(db)
    .await
    .context("resolving a redirect")?;
    Ok(moved.map(|slug| Resolved::Moved { slug }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_drops_punctuation() {
        assert_eq!(
            slugify("Musyawarah Desa: RKPDes 2027!"),
            "musyawarah-desa-rkpdes-2027"
        );
    }

    #[test]
    fn slugify_folds_diacritics_and_spaces() {
        assert_eq!(slugify("Pélatihan  Batik"), "pelatihan-batik");
        assert_eq!(slugify("Ærø Straße Œuvre Łódź"), "aero-strasse-oeuvre-lodz");
    }

    #[test]
    fn slugify_of_punctuation_is_empty() {
        assert_eq!(slugify("!!!"), "");
    }

    #[test]
    fn slugify_cuts_long_titles_on_a_dash() {
        let title = "kata ".repeat(40);
        assert_eq!(title.chars().count(), 200);
        let slug = slugify(&title);
        assert!(slug.len() <= SLUG_MAX, "{slug}");
        assert!(slug.len() >= SLUG_MAX - 5, "{slug}");
        assert!(slug.ends_with("kata"), "{slug}");
        assert!(!slug.ends_with('-'));
    }

    #[test]
    fn candidates_stay_within_the_limit() {
        assert_eq!(candidate("rapat-desa", 1), "rapat-desa");
        assert_eq!(candidate("rapat-desa", 2), "rapat-desa-2");
        let long = format!("{}-b", "a".repeat(77));
        let second = candidate(&long, 2);
        assert!(second.len() <= SLUG_MAX);
        assert!(is_valid(&second), "{second}");
    }

    #[test]
    fn slug_format() {
        assert!(is_valid("rapat-desa-2"));
        for bad in [
            "",
            "Rapat",
            "rapat--desa",
            "-rapat",
            "rapat-",
            "rapat desa",
            "ŕapat",
        ] {
            assert!(!is_valid(bad), "{bad}");
        }
        assert!(!is_valid(&"a".repeat(81)));
    }

    #[test]
    fn slugify_cuts_one_long_word_at_the_limit() {
        let slug = slugify(&"a".repeat(200));
        assert_eq!(slug, "a".repeat(SLUG_MAX));
    }
}
