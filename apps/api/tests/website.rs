mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use content_harness::Harness;
use serde_json::{Value, json};
use sqlx::PgPool;

const HERO: &str = "/api/admin/home-hero";

impl Harness {
    async fn hero(&self) -> Value {
        let reply = self.call(&self.admin, Method::GET, HERO, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// Save the hero as the Administrator, with the stored `updated_at`.
    async fn save_hero(&self, mut body: Value) -> content_harness::Reply {
        body["updated_at"] = self.hero().await["updated_at"].clone();
        self.call(&self.admin, Method::PUT, HERO, Some(body)).await
    }

    async fn api(&self, method: Method, uri: &str, body: Value) -> content_harness::Reply {
        self.call(&self.admin, method, uri, Some(body)).await
    }

    async fn audit_count(&self, summary: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM audit_entries WHERE object_type = 'village' AND summary = $1",
        )
        .bind(summary)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn hero_body(photo: &Value) -> Value {
    json!({
        "photo_asset_id": photo,
        "heading": "Selamat datang",
        "lead": "Desa yang rukun.",
        "button_label": "Profil",
        "button_target": "/profil",
    })
}

#[sqlx::test]
async fn hero_round_trip_and_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    let empty = h.hero().await;
    assert_eq!(empty["photo"], Value::Null);
    assert_eq!(empty["heading"], Value::Null);
    assert_eq!(empty["button_target"], Value::Null);
    let public = h.public("/api/public/village").await;
    assert_eq!(public.body["home_hero"]["button"], Value::Null);
    assert_eq!(public.body["home_hero"]["photo"], Value::Null);

    let photo = h.asset("image", "ready").await;
    let before = h.purge_jobs().await;
    let put = h.save_hero(hero_body(&json!(photo))).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(put.body["photo"]["id"], photo.to_string());
    assert_eq!(put.body["heading"], "Selamat datang");
    assert_eq!(put.body["button_target"], "/profil");
    assert_ne!(put.body["updated_at"], empty["updated_at"]);
    assert_eq!(h.audit_count("Home hero updated").await, 1);
    assert_eq!(h.purge_jobs().await, before + 1);

    let public = h.public("/api/public/village").await;
    let hero = &public.body["home_hero"];
    assert_eq!(hero["heading"], "Selamat datang");
    assert_eq!(hero["lead"], "Desa yang rukun.");
    assert_eq!(
        hero["button"],
        json!({"label": "Profil", "target": "/profil"})
    );
    assert_eq!(hero["photo"]["id"], photo.to_string());
    // R0's home keeps reading the hero from the same column.
    assert_eq!(public.body["hero"]["id"], photo.to_string());

    // The same values again change nothing: no Audit Entry, no purge.
    let same = h.save_hero(hero_body(&json!(photo))).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["updated_at"], put.body["updated_at"]);
    assert_eq!(h.audit_count("Home hero updated").await, 1);
    assert_eq!(h.purge_jobs().await, before + 1);

    // Empty strings clear a field and the photo goes with `null`.
    let cleared = h
        .save_hero(json!({
            "photo_asset_id": null, "heading": "  ", "lead": "", "button_label": null,
            "button_target": null,
        }))
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["photo"], Value::Null);
    assert_eq!(cleared.body["heading"], Value::Null);
    assert_eq!(cleared.body["lead"], Value::Null);
    assert_eq!(h.audit_count("Home hero updated").await, 2);
}

#[sqlx::test]
async fn hero_button_needs_both_parts(pool: PgPool) {
    let h = Harness::new(pool).await;
    for (label, target) in [
        (json!("Profil"), Value::Null),
        (Value::Null, json!("/profil")),
        (json!("  "), json!("/profil")),
    ] {
        let reply = h
            .save_hero(json!({
                "photo_asset_id": null, "heading": null, "lead": null,
                "button_label": label, "button_target": target,
            }))
            .await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{label} {target}"
        );
        assert_eq!(reply.field_error(), ("button_label", "button_incomplete"));
    }
    assert_eq!(h.audit_count("Home hero updated").await, 0);
}

#[sqlx::test]
async fn hero_target_must_be_a_site_path_or_https(pool: PgPool) {
    let h = Harness::new(pool).await;
    for target in [
        "profil",
        "//evil.example",
        "http://desa.example/profil",
        "javascript:alert(1)",
        "https://",
        "/with space",
    ] {
        let reply = h
            .save_hero(json!({
                "photo_asset_id": null, "heading": null, "lead": null,
                "button_label": "Buka", "button_target": target,
            }))
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{target}");
        assert_eq!(
            reply.field_error(),
            ("button_target", "link_target_invalid"),
            "{target}"
        );
    }
    for target in ["/berita?halaman=2", "https://desa.example/layanan"] {
        let reply = h
            .save_hero(json!({
                "photo_asset_id": null, "heading": null, "lead": null,
                "button_label": "Buka", "button_target": target,
            }))
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{target}: {}", reply.body);
    }
}

#[sqlx::test]
async fn hero_checks_lengths_and_photo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let long = |n: usize| json!("a".repeat(n));
    let reply = h
        .save_hero(json!({
            "photo_asset_id": null, "heading": long(121), "lead": long(301),
            "button_label": long(31), "button_target": "/profil",
        }))
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    let errors = reply.body["errors"].as_array().unwrap();
    let fields: Vec<_> = errors
        .iter()
        .map(|e| (e["field"].as_str().unwrap(), e["code"].as_str().unwrap()))
        .collect();
    assert_eq!(
        fields,
        [
            ("heading", "text_too_long"),
            ("lead", "text_too_long"),
            ("button_label", "text_too_long")
        ]
    );
    for photo in [
        h.asset("image", "pending").await,
        h.asset("document", "ready").await,
        uuid::Uuid::new_v4(),
    ] {
        let reply = h
            .save_hero(json!({
                "photo_asset_id": photo, "heading": null, "lead": null,
                "button_label": null, "button_target": null,
            }))
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "hero_not_ready", "{photo}");
    }
}

#[sqlx::test]
async fn hero_keys_are_required_and_writes_are_not_stale(pool: PgPool) {
    let h = Harness::new(pool).await;
    let current = h.hero().await;
    let missing = h
        .api(
            Method::PUT,
            HERO,
            json!({"photo_asset_id": null, "heading": null, "lead": null,
                   "button_label": null, "updated_at": current["updated_at"]}),
        )
        .await;
    assert_eq!(
        missing.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        missing.body
    );
    assert_eq!(missing.field_error(), ("button_target", "required"));

    let body = |heading: &str| {
        json!({"photo_asset_id": null, "heading": heading, "lead": null,
               "button_label": null, "button_target": null,
               "updated_at": current["updated_at"]})
    };
    let first = h.api(Method::PUT, HERO, body("Satu")).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let stale = h.api(Method::PUT, HERO, body("Dua")).await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "stale_write");
}

#[sqlx::test]
async fn hero_needs_content_publish(pool: PgPool) {
    let h = Harness::new(pool).await;
    let manager = h.user_with("pengelola", &["village.manage"]).await;
    let current = h.hero().await;
    let body = json!({"photo_asset_id": null, "heading": "X", "lead": null,
                      "button_label": null, "button_target": null,
                      "updated_at": current["updated_at"]});
    assert_eq!(
        h.call(&manager, Method::GET, HERO, None).await.status,
        StatusCode::FORBIDDEN
    );
    let put = h
        .call(&manager, Method::PUT, HERO, Some(body.clone()))
        .await;
    assert_eq!(put.status, StatusCode::FORBIDDEN);
    assert_eq!(put.code(), "permission_denied");

    // Reading takes content.write; writing takes content.publish.
    let writer = h.writer().await;
    assert_eq!(
        h.call(&writer, Method::GET, HERO, None).await.status,
        StatusCode::OK
    );
    assert_eq!(
        h.call(&writer, Method::PUT, HERO, Some(body)).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(h.audit_count("Home hero updated").await, 0);
}
