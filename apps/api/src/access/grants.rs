//! What a Role grants, read in one place (D-33). Every loader builds
//! [`Grants`] here, so the stored permission names become the catalogue's
//! Permissions, in its order, in one way.

use anyhow::Context;
use sqlx::PgConnection;

use super::{Permission, RoleRef};
use crate::ids::RoleId;

/// A Role and the Permissions it grants.
#[derive(Debug, Clone)]
pub struct Grants {
    pub role: RoleRef,
    /// In catalogue order: all of them for the Administrator Role.
    pub permissions: Vec<Permission>,
    /// The Role also holds names this release does not know: a newer release
    /// granted them, and this one runs after a rollback (D-71).
    pub has_unknown: bool,
}

impl Grants {
    /// Build the grants of one Role row, given the permission names stored
    /// for it. A name outside the catalogue grants nothing and sets
    /// `has_unknown`.
    pub(crate) fn from_row(
        id: RoleId,
        name: String,
        is_administrator: bool,
        stored: &[String],
    ) -> Self {
        let (permissions, has_unknown) = if is_administrator {
            (Permission::ALL.to_vec(), false)
        } else {
            let held: Vec<Permission> =
                stored.iter().filter_map(|name| name.parse().ok()).collect();
            let has_unknown = held.len() < stored.len();
            let permissions = Permission::ALL
                .into_iter()
                .filter(|permission| held.contains(permission))
                .collect();
            (permissions, has_unknown)
        };
        Self {
            role: RoleRef {
                id,
                name,
                is_administrator,
            },
            permissions,
            has_unknown,
        }
    }
}

/// Load a Role and what it grants, or `None` when no Role has that id.
///
/// # Errors
/// Fails when the query fails.
pub async fn for_role(conn: &mut PgConnection, role: RoleId) -> anyhow::Result<Option<Grants>> {
    sqlx::query!(
        r#"SELECT r.id AS "id: RoleId", r.name, r.is_administrator,
                  COALESCE(array_agg(rp.permission) FILTER (WHERE rp.permission IS NOT NULL), '{}')
                      AS "permissions!: Vec<String>"
           FROM roles r
           LEFT JOIN role_permissions rp ON rp.role_id = r.id
           WHERE r.id = $1
           GROUP BY r.id"#,
        role.0,
    )
    .fetch_optional(conn)
    .await
    .context("loading a role")
    .map(|found| {
        found.map(|row| Grants::from_row(row.id, row.name, row.is_administrator, &row.permissions))
    })
}
