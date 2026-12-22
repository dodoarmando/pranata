mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use common::{audit_line, audit_log};
use content_harness::Harness;
use serde_json::{Value, json};
use sqlx::PgPool;

const HERO: &str = "/api/admin/home-hero";
const WELCOME: &str = "/api/admin/welcome";
const PUBLIC_WELCOME: &str = "/api/public/welcome";
/// What a changed Home Hero records when every field differs.
const HERO_FIELDS: [&str; 5] = [
    "button_label",
    "button_target",
    "heading",
    "lead",
    "photo_asset_id",
];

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

    async fn welcome(&self) -> Value {
        let reply = self.call(&self.admin, Method::GET, WELCOME, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn save_welcome(&self, text: Value, portrait: Value) -> content_harness::Reply {
        let updated_at = self.welcome().await["updated_at"].clone();
        self.call(
            &self.admin,
            Method::PUT,
            WELCOME,
            Some(json!({"text": text, "portrait_asset_id": portrait, "updated_at": updated_at})),
        )
        .await
    }

    async fn api(&self, method: Method, uri: &str, body: Value) -> content_harness::Reply {
        self.call(&self.admin, method, uri, Some(body)).await
    }

    /// Record a village head Tenure for a new Official; answers the Tenure id.
    async fn head_tenure(&self, name: &str, starts_on: &str) -> String {
        let position: String =
            sqlx::query_scalar("SELECT id::text FROM positions WHERE kind = 'village_head'")
                .fetch_one(&self.pool)
                .await
                .unwrap();
        let official = self
            .api(
                Method::POST,
                "/api/admin/officials",
                json!({"name": name, "nipd": null, "photo_asset_id": null}),
            )
            .await;
        assert_eq!(official.status, StatusCode::CREATED, "{}", official.body);
        let tenure = self
            .api(
                Method::POST,
                "/api/admin/tenures",
                json!({
                    "position_id": position,
                    "official_id": official.str("id"),
                    "kind": "definitive",
                    "starts_on": starts_on,
                    "ends_on": null,
                    "decree_number": null,
                }),
            )
            .await;
        assert_eq!(tenure.status, StatusCode::CREATED, "{}", tenure.body);
        tenure.str("id")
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
    assert_eq!(
        audit_log(&h.pool).await.last(),
        Some(&audit_line("update", "village", "1", &HERO_FIELDS))
    );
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
    assert_eq!(
        audit_log(&h.pool).await.last(),
        Some(&audit_line("update", "village", "1", &HERO_FIELDS))
    );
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
            ("button_target", "hero_target_invalid"),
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

#[sqlx::test]
async fn welcome_is_signed_by_the_current_head(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.head_tenure("Budi Santoso", "2021-06-01").await;
    let portrait = h.asset("image", "ready").await;
    let before = h.purge_jobs().await;
    let put = h
        .save_welcome(json!("Salam.\n\nTerima kasih."), json!(portrait))
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(put.body["text"], "Salam.\n\nTerima kasih.");
    assert_eq!(put.body["portrait"]["id"], portrait.to_string());
    assert_eq!(put.body["warning"], Value::Null);
    let signer = &put.body["signer"];
    assert_eq!(signer["name"], "Budi Santoso");
    assert_eq!(signer["title"], "Kepala Desa");
    assert_eq!(signer["kind"], "definitive");
    assert_eq!(signer["starts_on"], "2021-06-01");
    assert_eq!(signer["ends_on"], Value::Null);
    assert_eq!(h.audit_count("Head's welcome updated").await, 1);
    assert_eq!(
        audit_log(&h.pool).await.last(),
        Some(&audit_line(
            "update",
            "village",
            "1",
            &["portrait_asset_id", "text"]
        ))
    );
    assert_eq!(h.purge_jobs().await, before + 1);

    let public = h.public(PUBLIC_WELCOME).await;
    assert_eq!(public.status, StatusCode::OK, "{}", public.body);
    assert_eq!(
        public.body["paragraphs"],
        json!(["Salam.", "Terima kasih."])
    );
    assert_eq!(public.body["portrait"]["id"], portrait.to_string());
    assert_eq!(public.body["signer"]["name"], "Budi Santoso");

    // Saving the same text again records nothing.
    let same = h
        .save_welcome(json!("  Salam.\n\nTerima kasih.  "), json!(portrait))
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(h.audit_count("Head's welcome updated").await, 1);
    assert_eq!(h.purge_jobs().await, before + 1);
}

#[sqlx::test]
async fn ended_head_warns_and_still_signs(pool: PgPool) {
    let h = Harness::new(pool).await;
    let tenure = h.head_tenure("Budi Santoso", "2021-06-01").await;
    let put = h.save_welcome(json!("Salam."), Value::Null).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let ended = h
        .api(
            Method::POST,
            &format!("/api/admin/tenures/{tenure}/end"),
            json!({"ends_on": "2026-06-30"}),
        )
        .await;
    assert_eq!(ended.status, StatusCode::OK, "{}", ended.body);

    let admin = h.welcome().await;
    assert_eq!(admin["warning"], "head_tenure_ended");
    assert_eq!(admin["signer"]["name"], "Budi Santoso");
    assert_eq!(admin["signer"]["ends_on"], "2026-06-30");

    let public = h.public(PUBLIC_WELCOME).await;
    assert_eq!(public.status, StatusCode::OK, "{}", public.body);
    assert_eq!(public.body["signer"]["name"], "Budi Santoso");
    assert_eq!(public.body["signer"]["starts_on"], "2021-06-01");
    assert_eq!(public.body["signer"]["ends_on"], "2026-06-30");

    // A new head takes over the signature, and the warning goes.
    h.head_tenure("Siti Aminah", "2026-07-01").await;
    let admin = h.welcome().await;
    assert_eq!(admin["warning"], Value::Null);
    assert_eq!(admin["signer"]["name"], "Siti Aminah");
}

#[sqlx::test]
async fn no_head_has_no_signer(pool: PgPool) {
    let h = Harness::new(pool).await;
    let admin = h.welcome().await;
    assert_eq!(admin["signer"], Value::Null);
    assert_eq!(admin["warning"], "no_village_head");
    assert_eq!(admin["text"], Value::Null);
    assert_eq!(admin["portrait"], Value::Null);

    let put = h.save_welcome(json!("Salam."), Value::Null).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let public = h.public(PUBLIC_WELCOME).await;
    assert_eq!(public.status, StatusCode::OK, "{}", public.body);
    assert_eq!(public.body["signer"], Value::Null);
    assert_eq!(public.body["paragraphs"], json!(["Salam."]));
}

#[sqlx::test]
async fn empty_welcome_is_404_publicly(pool: PgPool) {
    let h = Harness::new(pool).await;
    let empty = h.public(PUBLIC_WELCOME).await;
    assert_eq!(empty.status, StatusCode::NOT_FOUND);
    assert_eq!(empty.code(), "welcome_empty");

    // Blank text counts as empty.
    let blank = h.save_welcome(json!("  \n "), Value::Null).await;
    assert_eq!(blank.status, StatusCode::OK, "{}", blank.body);
    assert_eq!(blank.body["text"], Value::Null);
    assert_eq!(h.audit_count("Head's welcome updated").await, 0);
    assert_eq!(h.public(PUBLIC_WELCOME).await.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn public_welcome_is_404_before_setup(pool: PgPool) {
    let state = common::test_state(pool.clone());
    let app = pranata::app(state);
    let response = tower::ServiceExt::oneshot(
        app,
        axum::http::Request::builder()
            .uri(PUBLIC_WELCOME)
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["code"], "village_not_initialized");
}

#[sqlx::test]
async fn welcome_checks_text_portrait_and_staleness(pool: PgPool) {
    let h = Harness::new(pool).await;
    let long = h.save_welcome(json!("a".repeat(3001)), Value::Null).await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(long.field_error(), ("text", "text_too_long"));
    let limit = h.save_welcome(json!("a".repeat(3000)), Value::Null).await;
    assert_eq!(limit.status, StatusCode::OK, "{}", limit.body);

    for portrait in [
        h.asset("image", "pending").await,
        h.asset("document", "ready").await,
        uuid::Uuid::new_v4(),
    ] {
        let reply = h.save_welcome(json!("Salam."), json!(portrait)).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "photo_not_ready", "{portrait}");
    }

    let current = h.welcome().await;
    let body = |text: &str| json!({"text": text, "portrait_asset_id": null, "updated_at": current["updated_at"]});
    assert_eq!(
        h.api(Method::PUT, WELCOME, body("Satu")).await.status,
        StatusCode::OK
    );
    let stale = h.api(Method::PUT, WELCOME, body("Dua")).await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "stale_write");

    let missing = h
        .api(
            Method::PUT,
            WELCOME,
            json!({"text": null, "updated_at": h.welcome().await["updated_at"]}),
        )
        .await;
    assert_eq!(
        missing.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        missing.body
    );
    assert_eq!(missing.field_error(), ("portrait_asset_id", "required"));
}

#[sqlx::test]
async fn welcome_needs_content_publish(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let nobody = h.user_with("kosong", &[]).await;
    let current = h.welcome().await;
    let body = json!({"text": "X", "portrait_asset_id": null, "updated_at": current["updated_at"]});
    assert_eq!(
        h.call(&writer, Method::GET, WELCOME, None).await.status,
        StatusCode::OK
    );
    assert_eq!(
        h.call(&nobody, Method::GET, WELCOME, None).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        h.call(&writer, Method::PUT, WELCOME, Some(body))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(h.audit_count("Head's welcome updated").await, 0);
}
