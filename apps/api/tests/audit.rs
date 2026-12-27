mod common;

use pranata::audit::{AuditAction, FieldChange, NewAuditEntry, diff, record};
use pranata::ids::{ResidentId, UserId};
use pranata::population::history;
use serde_json::{Value, json};
use sqlx::PgPool;

fn entry() -> NewAuditEntry<'static> {
    NewAuditEntry {
        actor: None,
        action: AuditAction::Update,
        object_type: "page",
        object_id: "p1".into(),
        summary: "Edited page".into(),
        changes: vec![FieldChange::plain("title", json!("a"), json!("b"))],
        residents: &[],
    }
}

#[sqlx::test]
async fn record_inserts_entry(pool: PgPool) {
    let mut tx = pool.begin().await.unwrap();
    let id = record(&mut tx, entry()).await.unwrap();
    tx.commit().await.unwrap();

    let row = sqlx::query!(
        r#"SELECT action, object_type, object_id, summary, changes, actor FROM audit_entries WHERE id = $1"#,
        id.0
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.action, "update");
    assert_eq!(row.object_type, "page");
    assert_eq!(row.object_id, "p1");
    assert_eq!(row.summary, "Edited page");
    assert_eq!(
        row.changes,
        json!([{"field": "title", "before": "a", "after": "b"}])
    );
    assert!(row.actor.is_none());
}

#[sqlx::test]
async fn record_with_actor_stores_it(pool: PgPool) {
    // `audit_entries.actor` is a foreign key to `users`, so the actor must exist.
    let role = common::administrator_role(&pool).await;
    let actor = sqlx::query_scalar!(
        r#"INSERT INTO users (username, display_name, role_id) VALUES ('petugas', 'Petugas', $1)
           RETURNING id AS "id: UserId""#,
        role.0
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let mut tx = pool.begin().await.unwrap();
    let id = record(
        &mut tx,
        NewAuditEntry {
            actor: Some(actor),
            ..entry()
        },
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let stored = sqlx::query_scalar!("SELECT actor FROM audit_entries WHERE id = $1", id.0)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(stored, Some(actor.0));
}

/// A resident reads which Role handled their data then (D-94), not the one the
/// User holds now. An entry of before this was stored tells today's.
#[sqlx::test]
async fn an_entry_keeps_the_role_of_its_time(pool: PgPool) {
    let role = async |name: &str| {
        sqlx::query_scalar!("INSERT INTO roles (name) VALUES ($1) RETURNING id", name)
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let (operator, treasurer) = (role("Operator").await, role("Bendahara").await);
    let actor = sqlx::query_scalar!(
        r#"INSERT INTO users (username, display_name, role_id) VALUES ('petugas', 'Petugas', $1)
           RETURNING id AS "id: UserId""#,
        operator
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let resident = ResidentId(uuid::Uuid::new_v4());
    let mut conn = pool.acquire().await.unwrap();
    for actor in [Some(actor), None] {
        let entry = NewAuditEntry {
            actor,
            residents: &[resident],
            ..entry()
        };
        record(&mut conn, entry).await.unwrap();
    }
    sqlx::query!(
        "UPDATE users SET role_id = $2 WHERE id = $1",
        actor.0,
        treasurer
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE roles SET name = 'Operator lama' WHERE id = $1",
        operator
    )
    .execute(&pool)
    .await
    .unwrap();

    let stored = sqlx::query_scalar!("SELECT actor_role FROM audit_entries ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(stored, [Some("Operator".to_owned()), None]);
    let told = async |conn: &mut sqlx::PgConnection| -> Vec<Option<String>> {
        let lines = history::of(conn, resident).await.unwrap();
        lines.into_iter().map(|line| line.role).collect()
    };
    assert_eq!(told(&mut conn).await, [Some("Operator".to_owned()), None]);

    sqlx::query!("UPDATE audit_entries SET actor_role = NULL")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(told(&mut conn).await, [Some("Bendahara".to_owned()), None]);
}

#[sqlx::test]
async fn rollback_discards_audit_entry(pool: PgPool) {
    let mut tx = pool.begin().await.unwrap();
    record(&mut tx, entry()).await.unwrap();
    tx.rollback().await.unwrap();

    let count = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM audit_entries"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[test]
fn action_names_are_pinned_and_match_serde() {
    let expected = [
        (AuditAction::Create, "create"),
        (AuditAction::Update, "update"),
        (AuditAction::Publish, "publish"),
        (AuditAction::Unpublish, "unpublish"),
        (AuditAction::Submit, "submit"),
        (AuditAction::Deactivate, "deactivate"),
        (AuditAction::Delete, "delete"),
        (AuditAction::SignIn, "sign_in"),
        (AuditAction::SignOut, "sign_out"),
        (AuditAction::Reveal, "reveal"),
        (AuditAction::Print, "print"),
        (AuditAction::Import, "import"),
    ];
    for (action, name) in expected {
        assert_eq!(action.as_str(), name);
        assert_eq!(serde_json::to_value(action).unwrap(), json!(name));
    }
}

#[test]
fn diff_lists_only_changed_fields() {
    let changes = diff(&json!({"a": 1, "b": 2}), &json!({"a": 1, "b": 3}));
    assert_eq!(changes, vec![FieldChange::plain("b", json!(2), json!(3))]);
}

#[test]
fn diff_is_sorted_and_treats_missing_as_null() {
    let changes = diff(&json!({"z": 1, "m": 1}), &json!({"z": 2, "a": 5}));
    let fields: Vec<&str> = changes.iter().map(|c| c.field.as_str()).collect();
    assert_eq!(fields, ["a", "m", "z"]);
    assert_eq!(changes[0].before, Value::Null);
    assert_eq!(changes[1].after, Value::Null);
}

// Runtime SQL on purpose: the statements are caller-supplied so one helper can
// try INSERT/UPDATE/DELETE/TRUNCATE under `SET LOCAL ROLE`; the compile-time
// macros would run them as the connecting superuser at build time instead.
/// Run one statement as the app role inside a transaction that is rolled back.
async fn as_app(pool: &PgPool, sql: &'static str) -> Result<u64, sqlx::Error> {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL ROLE pranata_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    let result = sqlx::query(sql).execute(&mut *tx).await;
    tx.rollback().await.unwrap();
    result.map(|r| r.rows_affected())
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .map(std::borrow::Cow::into_owned)
}

const INSERT: &str = "INSERT INTO audit_entries (action, object_type, object_id, summary) VALUES ('create', 'page', 'p1', 's')";

#[sqlx::test]
async fn app_role_can_insert_and_select_audit(pool: PgPool) {
    // audit_entries is created by a migration after 0001, so a successful
    // insert also proves the default-privilege grants reach later tables.
    assert_eq!(as_app(&pool, INSERT).await.unwrap(), 1);
    as_app(&pool, "SELECT * FROM audit_entries").await.unwrap();
}

#[sqlx::test]
async fn app_role_cannot_update_audit(pool: PgPool) {
    sqlx::query(INSERT).execute(&pool).await.unwrap();
    let err = as_app(&pool, "UPDATE audit_entries SET summary = 'x'")
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
}

#[sqlx::test]
async fn app_role_cannot_delete_audit(pool: PgPool) {
    sqlx::query(INSERT).execute(&pool).await.unwrap();
    let err = as_app(&pool, "DELETE FROM audit_entries")
        .await
        .unwrap_err();
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
}

#[sqlx::test]
async fn app_role_cannot_truncate_audit(pool: PgPool) {
    let err = as_app(&pool, "TRUNCATE audit_entries").await.unwrap_err();
    assert_eq!(sqlstate(&err).as_deref(), Some("42501"));
}
