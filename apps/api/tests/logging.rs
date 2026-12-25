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

/// A check violation quotes the whole row, which for a Resident is a person.
#[sqlx::test]
async fn a_refused_resident_is_not_in_the_log(pool: PgPool) {
    let logs = common::capture_logs();
    let family = uuid::Uuid::new_v4();
    // No region tree here, so the Family stands nowhere.
    sqlx::query("ALTER TABLE families ALTER COLUMN rt_id DROP NOT NULL")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO families (id) VALUES ($1)")
        .bind(family)
        .execute(&pool)
        .await
        .unwrap();
    let error = sqlx::query(
        "INSERT INTO residents (family_id, position, nik, name, sex, relationship, mother_name)
         VALUES ($1, 1, $2, '', 'male', 'head', $3)",
    )
    .bind(family)
    .bind("9999991203800001")
    .bind("Tukinem")
    .execute(&pool)
    .await
    .unwrap_err();
    assert!(format!("{error:?}").contains("Tukinem"), "{error:?}");

    let _ = ApiError::from(error).into_response();
    let output = logs.text();
    assert!(output.contains("residents_name_check"), "{output}");
    for secret in ["9999991203800001", "Tukinem"] {
        assert!(!output.contains(secret), "{output}");
    }
}
