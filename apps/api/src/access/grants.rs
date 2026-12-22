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
}

impl Grants {
    /// Build the grants of one Role row, given the permission names stored
    /// for it.
    ///
    /// # Errors
    /// Fails when a stored name is not in the catalogue, which the check
    /// constraint rules out.
    pub(crate) fn from_row(
        id: RoleId,
        name: String,
        is_administrator: bool,
        stored: &[String],
    ) -> anyhow::Result<Self> {
        let permissions = if is_administrator {
            Permission::ALL.to_vec()
        } else {
            let held = stored
                .iter()
                .map(|name| name.parse::<Permission>())
                .collect::<Result<Vec<_>, _>>()
                .context("reading role permissions")?;
            Permission::ALL
                .into_iter()
                .filter(|permission| held.contains(permission))
                .collect()
        };
        Ok(Self {
            role: RoleRef {
                id,
                name,
                is_administrator,
            },
            permissions,
        })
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
    .context("loading a role")?
    .map(|row| Grants::from_row(row.id, row.name, row.is_administrator, &row.permissions))
    .transpose()
}
