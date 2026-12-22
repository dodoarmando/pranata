use anyhow::{Context, Result};
use sqlx::{PgPool, postgres::PgPoolOptions};

/// Apply embedded migrations with the owner role.
///
/// # Errors
/// Fails when the database is unreachable or a migration fails.
pub async fn migrate(owner_url: &str) -> Result<()> {
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(owner_url)
        .await
        .context("connecting with the migration (owner) URL")?;
    run_migrations(&pool).await?;
    pool.close().await;
    Ok(())
}

/// Apply the embedded migrations that are not applied yet.
///
/// Migrations that the database has but this binary does not know are
/// ignored: after a rollback the previous release must start on the schema of
/// the newer one (expand/contract, D-50).
///
/// # Errors
/// Fails when a migration fails or an applied one was edited.
pub async fn run_migrations(pool: &PgPool) -> Result<()> {
    sqlx::migrate!("./migrations")
        .set_ignore_missing(true)
        .run(pool)
        .await
        .context("running migrations")
}

/// Connect the runtime pool with the restricted app role.
///
/// # Errors
/// Fails when the database is unreachable.
pub async fn connect(app_url: &str) -> Result<PgPool> {
    PgPoolOptions::new()
        .max_connections(10)
        // No JIT on the runtime pool: JIT compile time can cost more than a
        // short OLTP query on a small VPS. PostgreSQL 19 defaults `jit` to off,
        // so this pins it against a server that turns it on. The migration
        // pool keeps the server's default.
        //
        // A runtime `sqlx::query`, not `query!` (D-39): `SET` is a utility
        // statement with no result to check at compile time.
        .after_connect(|connection, _meta| {
            Box::pin(async move {
                sqlx::query("SET jit = off").execute(connection).await?;
                Ok(())
            })
        })
        .connect(app_url)
        .await
        .context("connecting with the app URL")
}
