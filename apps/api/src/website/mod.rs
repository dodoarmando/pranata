//! Single-record contents of the public home page: the Home Hero and the
//! Head's Welcome. Both live on the `village` row, have no status and are
//! live when saved (D-23); each write holds its change, Audit Entry and cache
//! purge job in one transaction (D-35, D-12).

pub mod hero;
pub mod welcome;

use anyhow::Context;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ApiError;

/// Trimmed text, or `None` when nothing is left (empty optional strings are
/// stored as null).
fn clean(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// A photo must be an image that finished processing; `code` is the 422 to
/// answer with otherwise.
async fn ensure_image_ready(
    conn: &mut PgConnection,
    id: Uuid,
    code: &'static str,
) -> Result<(), ApiError> {
    let ready = sqlx::query_scalar!(
        r#"SELECT EXISTS (
               SELECT 1 FROM media_assets
               WHERE id = $1 AND kind = 'image' AND status = 'ready'
           ) AS "ready!""#,
        id
    )
    .fetch_one(conn)
    .await
    .context("checking the photo asset")?;
    if ready {
        Ok(())
    } else {
        Err(ApiError::Unprocessable(code))
    }
}
