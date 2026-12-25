//! What errors leave in the logs (D-70).

mod common;

use axum::response::IntoResponse;
use pranata::error::ApiError;
use sqlx::PgPool;

#[sqlx::test]
async fn an_internal_error_is_logged_without_the_value_it_quotes(pool: PgPool) {
    let logs = common::capture_logs();
    // A parameter, as the API sends values: sqlx logs the statement's text.
    let insert = || {
        sqlx::query("INSERT INTO categories (name) VALUES ($1)")
            .bind("rahasia-9999991203800001")
            .execute(&pool)
    };
    insert().await.unwrap();
    let error = insert().await.unwrap_err();
    assert!(
        format!("{error:?}").contains("rahasia-9999991203800001"),
        "the detail quotes the value"
    );

    let _ = ApiError::from(error).into_response();
    let output = logs.text();
    assert!(output.contains("duplicate key value"), "{output}");
    assert!(!output.contains("rahasia-9999991203800001"), "{output}");
}
