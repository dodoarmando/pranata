//! Who may edit, delete and move a workflow item (D-23, D-31). Pure rules; the
//! callers hold the item's row lock while they apply them.

use super::ContentStatus;
use crate::{ApiError, access::Permission, auth::CurrentUser, ids::UserId};

/// The acting User, reduced to what the rules look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Actor {
    pub id: UserId,
    pub can_write: bool,
    pub can_publish: bool,
}

impl From<&CurrentUser> for Actor {
    fn from(user: &CurrentUser) -> Self {
        Self {
            id: user.id,
            can_write: user.permissions.contains(&Permission::ContentWrite),
            can_publish: user.permissions.contains(&Permission::ContentPublish),
        }
    }
}

/// The item, reduced to what the rules look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemState {
    pub author: UserId,
    pub status: ContentStatus,
}

/// A move between statuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// Draft → Submitted, by the author.
    Submit,
    /// Submitted → Draft, by the author or a publisher.
    Withdraw,
    /// Draft or Submitted → Published, by a publisher.
    Publish,
    /// Published → Draft, by a publisher.
    Unpublish,
}

/// What deleting an item asks for beyond the edit rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteNeeds {
    Nothing,
    /// A Published item: Sudo Mode (D-31).
    Sudo,
}

fn not_editable() -> ApiError {
    ApiError::Forbidden("content_not_editable")
}

/// A publisher edits anything; a writer only their own Draft or Submitted item.
///
/// # Errors
/// 403 `content_not_editable` otherwise.
pub fn can_edit(actor: &Actor, item: &ItemState) -> Result<(), ApiError> {
    let own_unpublished = actor.can_write
        && actor.id == item.author
        && matches!(item.status, ContentStatus::Draft | ContentStatus::Submitted);
    if actor.can_publish || own_unpublished {
        Ok(())
    } else {
        Err(not_editable())
    }
}

/// Draft and Submitted items follow [`can_edit`]; a Published item may only be
/// deleted by a publisher, in Sudo Mode.
///
/// # Errors
/// 403 `content_not_editable`.
pub fn can_delete(actor: &Actor, item: &ItemState) -> Result<DeleteNeeds, ApiError> {
    match item.status {
        ContentStatus::Draft | ContentStatus::Submitted => {
            can_edit(actor, item).map(|()| DeleteNeeds::Nothing)
        }
        ContentStatus::Published if actor.can_publish => Ok(DeleteNeeds::Sudo),
        ContentStatus::Published => Err(not_editable()),
    }
}

/// The status `t` leads to. Checked in the order Permission, ownership, state.
///
/// # Errors
/// 403 `permission_denied` without the Permission the move needs; 403
/// `content_not_editable` when a writer acts on someone else's item (or anyone
/// but the author submits); 409 `invalid_transition` from a wrong status.
pub fn transition(
    actor: &Actor,
    item: &ItemState,
    t: Transition,
) -> Result<ContentStatus, ApiError> {
    let is_author = actor.id == item.author;
    let (allowed, owner_ok, from_ok, to) = match t {
        Transition::Submit => (
            actor.can_write || actor.can_publish,
            is_author,
            item.status == ContentStatus::Draft,
            ContentStatus::Submitted,
        ),
        Transition::Withdraw => (
            actor.can_write || actor.can_publish,
            is_author || actor.can_publish,
            item.status == ContentStatus::Submitted,
            ContentStatus::Draft,
        ),
        Transition::Publish => (
            actor.can_publish,
            true,
            matches!(item.status, ContentStatus::Draft | ContentStatus::Submitted),
            ContentStatus::Published,
        ),
        Transition::Unpublish => (
            actor.can_publish,
            true,
            item.status == ContentStatus::Published,
            ContentStatus::Draft,
        ),
    };
    if !allowed {
        return Err(ApiError::Forbidden("permission_denied"));
    }
    if !owner_ok {
        return Err(not_editable());
    }
    if !from_ok {
        return Err(ApiError::Conflict("invalid_transition"));
    }
    Ok(to)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    fn user(n: u128) -> UserId {
        UserId(Uuid::from_u128(n))
    }

    const WRITER: Actor = Actor {
        id: UserId(Uuid::from_u128(1)),
        can_write: true,
        can_publish: false,
    };
    const OTHER_WRITER: Actor = Actor {
        id: UserId(Uuid::from_u128(2)),
        can_write: true,
        can_publish: false,
    };
    const PUBLISHER: Actor = Actor {
        id: UserId(Uuid::from_u128(3)),
        can_write: false,
        can_publish: true,
    };

    fn item(author: UserId, status: ContentStatus) -> ItemState {
        ItemState { author, status }
    }

    fn code<T: std::fmt::Debug>(result: Result<T, ApiError>) -> (u16, &'static str) {
        match result {
            Err(ApiError::Forbidden(code)) => (403, code),
            Err(ApiError::Conflict(code)) => (409, code),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn writer_edits_own_draft() {
        assert!(can_edit(&WRITER, &item(user(1), ContentStatus::Draft)).is_ok());
        assert!(can_edit(&WRITER, &item(user(1), ContentStatus::Submitted)).is_ok());
    }

    #[test]
    fn writer_cannot_edit_others_draft() {
        assert_eq!(
            code(can_edit(
                &OTHER_WRITER,
                &item(user(1), ContentStatus::Draft)
            )),
            (403, "content_not_editable")
        );
    }

    #[test]
    fn writer_cannot_edit_own_published() {
        assert_eq!(
            code(can_edit(&WRITER, &item(user(1), ContentStatus::Published))),
            (403, "content_not_editable")
        );
    }

    #[test]
    fn publisher_edits_anything() {
        for status in [
            ContentStatus::Draft,
            ContentStatus::Submitted,
            ContentStatus::Published,
        ] {
            assert!(can_edit(&PUBLISHER, &item(user(1), status)).is_ok());
        }
    }

    #[test]
    fn user_without_content_permissions_edits_nothing() {
        let nobody = Actor {
            id: user(1),
            can_write: false,
            can_publish: false,
        };
        assert_eq!(
            code(can_edit(&nobody, &item(user(1), ContentStatus::Draft))),
            (403, "content_not_editable")
        );
    }

    #[test]
    fn writer_submits_own_draft() {
        assert_eq!(
            transition(
                &WRITER,
                &item(user(1), ContentStatus::Draft),
                Transition::Submit
            )
            .unwrap(),
            ContentStatus::Submitted
        );
        assert_eq!(
            code(transition(
                &OTHER_WRITER,
                &item(user(1), ContentStatus::Draft),
                Transition::Submit
            )),
            (403, "content_not_editable")
        );
        assert_eq!(
            code(transition(
                &WRITER,
                &item(user(1), ContentStatus::Submitted),
                Transition::Submit
            )),
            (409, "invalid_transition")
        );
    }

    #[test]
    fn writer_cannot_publish() {
        for t in [Transition::Publish, Transition::Unpublish] {
            assert_eq!(
                code(transition(
                    &WRITER,
                    &item(user(1), ContentStatus::Submitted),
                    t
                )),
                (403, "permission_denied")
            );
        }
    }

    #[test]
    fn publisher_publishes_submitted_and_draft() {
        for status in [ContentStatus::Draft, ContentStatus::Submitted] {
            assert_eq!(
                transition(&PUBLISHER, &item(user(1), status), Transition::Publish).unwrap(),
                ContentStatus::Published
            );
        }
    }

    #[test]
    fn withdraw_by_author_and_publisher() {
        let submitted = item(user(1), ContentStatus::Submitted);
        for actor in [WRITER, PUBLISHER] {
            assert_eq!(
                transition(&actor, &submitted, Transition::Withdraw).unwrap(),
                ContentStatus::Draft
            );
        }
        assert_eq!(
            code(transition(&OTHER_WRITER, &submitted, Transition::Withdraw)),
            (403, "content_not_editable")
        );
        assert_eq!(
            code(transition(
                &WRITER,
                &item(user(1), ContentStatus::Draft),
                Transition::Withdraw
            )),
            (409, "invalid_transition")
        );
    }

    #[test]
    fn unpublish_returns_to_draft() {
        assert_eq!(
            transition(
                &PUBLISHER,
                &item(user(1), ContentStatus::Published),
                Transition::Unpublish
            )
            .unwrap(),
            ContentStatus::Draft
        );
        assert_eq!(
            code(transition(
                &PUBLISHER,
                &item(user(1), ContentStatus::Draft),
                Transition::Unpublish
            )),
            (409, "invalid_transition")
        );
    }

    #[test]
    fn publish_twice_is_invalid_transition() {
        assert_eq!(
            code(transition(
                &PUBLISHER,
                &item(user(1), ContentStatus::Published),
                Transition::Publish
            )),
            (409, "invalid_transition")
        );
    }

    #[test]
    fn published_delete_needs_sudo() {
        assert_eq!(
            can_delete(&PUBLISHER, &item(user(1), ContentStatus::Published)).unwrap(),
            DeleteNeeds::Sudo
        );
        assert_eq!(
            code(can_delete(
                &WRITER,
                &item(user(1), ContentStatus::Published)
            )),
            (403, "content_not_editable")
        );
    }

    #[test]
    fn unpublished_delete_follows_the_edit_rules() {
        for status in [ContentStatus::Draft, ContentStatus::Submitted] {
            assert_eq!(
                can_delete(&WRITER, &item(user(1), status)).unwrap(),
                DeleteNeeds::Nothing
            );
            assert_eq!(
                can_delete(&PUBLISHER, &item(user(1), status)).unwrap(),
                DeleteNeeds::Nothing
            );
            assert_eq!(
                code(can_delete(&OTHER_WRITER, &item(user(1), status))),
                (403, "content_not_editable")
            );
        }
    }
}
