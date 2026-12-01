//! The Village government: Positions, Officials and Tenures.

use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::media::MediaRef;

/// An Official as other screens refer to them.
///
/// A placeholder shape the Official work extends (Task 9).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct OfficialRef {
    pub id: Uuid,
    pub name: String,
    pub nipd: Option<String>,
    pub photo: Option<MediaRef>,
}
