//! The link between a User and the Official they are: an Official belongs to
//! at most one User. [`super::users`] calls this inside its own transaction.

use anyhow::Context;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::{
    ApiError, FieldError,
    ids::{OfficialId, UserId},
};

/// An Official a User may be linked to, locked for the transaction.
pub(super) struct LinkTarget {
    id: Uuid,
    name: String,
    is_active: bool,
    user_id: Option<Uuid>,
}

async fn lock_official(conn: &mut PgConnection, id: Uuid) -> anyhow::Result<Option<LinkTarget>> {
    sqlx::query_as!(
        LinkTarget,
        "SELECT id, name, is_active, user_id FROM officials WHERE id = $1 FOR NO KEY UPDATE",
        id
    )
    .fetch_optional(conn)
    .await
    .context("locking the official")
}

fn official_not_found() -> FieldError {
    FieldError {
        field: "official_id".to_owned(),
        code: "official_not_found".to_owned(),
    }
}

/// The Official a request names, unless they are missing or inactive (a
/// field error). `current` is the Official the User already is: naming them
/// again is no change, so they pass whatever their state.
pub(super) async fn find_official(
    conn: &mut PgConnection,
    id: Option<OfficialId>,
    current: Option<Uuid>,
    errors: &mut Vec<FieldError>,
) -> anyhow::Result<Option<LinkTarget>> {
    let Some(id) = id else {
        return Ok(None);
    };
    let found = lock_official(conn, id.0).await?;
    match &found {
        Some(official) if official.is_active || current == Some(official.id) => {}
        _ => errors.push(official_not_found()),
    }
    Ok(found)
}

/// 409 `official_linked` when the Official is another User's.
pub(super) fn ensure_unlinked(
    official: Option<&LinkTarget>,
    user: Option<UserId>,
) -> Result<(), ApiError> {
    match official {
        Some(official)
            if official
                .user_id
                .is_some_and(|linked| Some(UserId(linked)) != user) =>
        {
            Err(ApiError::Conflict("official_linked"))
        }
        _ => Ok(()),
    }
}

/// The Official a User is linked to now and the one a request asks for.
#[allow(
    clippy::option_option,
    reason = "absent, null and an Official are three cases"
)]
pub(super) struct LinkChange {
    current: Option<(Uuid, String)>,
    /// `None` when the request has no `official_id`.
    asked: Option<Option<LinkTarget>>,
}

impl LinkChange {
    pub(super) fn requested(&self) -> Option<&LinkTarget> {
        self.asked.as_ref().and_then(Option::as_ref)
    }

    pub(super) fn before(&self) -> Option<&str> {
        self.current.as_ref().map(|(_, name)| name.as_str())
    }

    pub(super) fn after(&self) -> Option<&str> {
        match &self.asked {
            Some(asked) => asked.as_ref().map(|official| official.name.as_str()),
            None => self.before(),
        }
    }

    pub(super) fn changed(&self) -> bool {
        self.asked.is_some()
            && self.current.as_ref().map(|(id, _)| *id) != self.requested().map(|o| o.id)
    }
}

/// Read the User's link and lock the Official a request names.
#[allow(
    clippy::option_option,
    reason = "absent, null and an Official are three cases"
)]
pub(super) async fn read_link_request(
    conn: &mut PgConnection,
    user: UserId,
    asked: Option<Option<OfficialId>>,
    errors: &mut Vec<FieldError>,
) -> anyhow::Result<LinkChange> {
    let current = sqlx::query!("SELECT id, name FROM officials WHERE user_id = $1", user.0)
        .fetch_optional(&mut *conn)
        .await?
        .map(|row| (row.id, row.name));
    let asked = match asked {
        Some(official) => {
            let current_id = current.as_ref().map(|(id, _)| *id);
            Some(find_official(conn, official, current_id, errors).await?)
        }
        None => None,
    };
    Ok(LinkChange { current, asked })
}

/// Link `user` to `official`, or to nobody, freeing any earlier Official.
pub(super) async fn set_link(
    conn: &mut PgConnection,
    user: UserId,
    official: Option<&LinkTarget>,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE officials SET user_id = NULL WHERE user_id = $1",
        user.0
    )
    .execute(&mut *conn)
    .await
    .context("unlinking the official")?;
    if let Some(official) = official {
        sqlx::query!(
            "UPDATE officials SET user_id = $2 WHERE id = $1",
            official.id,
            user.0
        )
        .execute(conn)
        .await
        .context("linking the official")?;
    }
    Ok(())
}
