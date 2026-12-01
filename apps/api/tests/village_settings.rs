mod common;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::test_state;
use http_body_util::BodyExt;
use pranata::{
    auth,
    region_codes::VillageCode,
    village::{self, SetupChoices},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery";

struct Reply {
    status: StatusCode,
    body: Value,
}

struct Harness {
    pool: PgPool,
    app: Router,
    cookie: String,
    csrf: String,
    user_id: Uuid,
}

impl Harness {
    async fn new(pool: PgPool) -> Self {
        let state = test_state(pool.clone());
        village::init(
            &pool,
            &VillageCode::parse("14.05.03.2002").unwrap(),
            &SetupChoices::default(),
            None,
        )
        .await
        .unwrap();
        let app = pranata::app(state.clone());
        let hash = auth::password::hash_password(PASSWORD).unwrap();
        let role = common::administrator_role(&pool).await;
        let user_id = sqlx::query_scalar!(
            "INSERT INTO users (username, display_name, password_hash, role_id)
             VALUES ('budi', 'Budi Santoso', $1, $2) RETURNING id",
            hash,
            role.0
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let login = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": "budi", "password": PASSWORD}).to_string(),
            ))
            .unwrap();
        let response = app.clone().oneshot(login).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let csrf = serde_json::from_slice::<Value>(&bytes).unwrap()["csrf_token"]
            .as_str()
            .unwrap()
            .to_owned();
        Self {
            pool,
            app,
            cookie,
            csrf,
            user_id,
        }
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn get_settings(&self) -> Reply {
        self.send(
            Request::builder()
                .uri("/api/admin/village/settings")
                .header(header::COOKIE, &self.cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn put_settings(&self, body: &Value) -> Reply {
        self.send(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/admin/village/settings")
                .header(header::COOKIE, &self.cookie)
                .header("x-csrf-token", &self.csrf)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    async fn public_village(&self) -> Reply {
        self.send(
            Request::builder()
                .uri("/api/public/village")
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// Insert an image or document asset with one 480 px variant when ready.
    async fn asset(&self, kind: &str, status: &str) -> Uuid {
        let sha = Uuid::new_v4().as_bytes().repeat(2);
        let id = sqlx::query_scalar!(
            "INSERT INTO media_assets (sha256, kind, mime, original_name, bytes, status, created_by)
             VALUES ($1, $2, 'image/jpeg', 'a.jpg', 10, $3, $4) RETURNING id",
            sha,
            kind,
            status,
            self.user_id,
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        if status == "ready" && kind == "image" {
            let path = format!("public/ab/{id}-480.webp");
            sqlx::query!(
                "INSERT INTO media_variants (asset_id, width, path, bytes) VALUES ($1, 480, $2, 10)",
                id,
                path
            )
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }
}

fn valid(updated_at: &Value, logo: Option<Uuid>) -> Value {
    json!({
        "hamlet_term": "Banjar",
        "region_has_rw": false,
        "logo_asset_id": logo,
        "primary_colour": "#0A5C36",
        "office": {
            "address": "Jl. Lintas Timur No. 1",
            "postal_code": "28381",
            "phone": "+62 761 123-456",
            "email": "desa@example.go.id",
            "whatsapp": "081234567890"
        },
        "office_hours": [
            {"day": 5, "opens": "08:00", "closes": "11:30"},
            {"day": 1, "opens": "08:00", "closes": "15:30"}
        ],
        "social_links": [
            {"kind": "youtube", "url": "https://www.youtube.com/@desa"},
            {"kind": "facebook", "url": "https://m.facebook.com/desa"}
        ],
        "tile_source": "esri_world_imagery",
        "service_url": "https://layanan.example.go.id",
        "updated_at": updated_at,
    })
}

async fn job_count(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn settings_audits(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM audit_entries
           WHERE object_type = 'village' AND action = 'update'"#
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn with(body: &Value, key: &str, value: Value) -> Value {
    let mut body = body.clone();
    body[key] = value;
    body
}

fn codes(reply: &Reply) -> Vec<(String, String)> {
    reply.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["field"].as_str().unwrap().to_owned(),
                e["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn one(field: &str, code: &str) -> Vec<(String, String)> {
    vec![(field.to_owned(), code.to_owned())]
}

#[sqlx::test]
async fn settings_round_trip_with_audit(pool: PgPool) {
    let h = Harness::new(pool).await;
    let logo = h.asset("image", "ready").await;
    let current = h.get_settings().await;
    assert_eq!(current.status, StatusCode::OK, "{}", current.body);
    assert_eq!(current.body["hamlet_term"], "Dusun");
    assert_eq!(current.body["tile_source"], "openstreetmap");
    assert_eq!(current.body["office_hours"], json!([]));
    assert_eq!(current.body["primary_colour"], Value::Null);

    let body = valid(&current.body["updated_at"], Some(logo));
    let put = h.put_settings(&body).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let again = h.get_settings().await;
    assert_eq!(again.body, put.body);
    assert_eq!(again.body["hamlet_term"], "Banjar");
    assert_eq!(again.body["region_has_rw"], false);
    assert_eq!(again.body["logo"]["id"], logo.to_string());
    assert_eq!(again.body["primary_colour"], "#0a5c36");
    assert_eq!(again.body["office"]["postal_code"], "28381");
    assert_eq!(
        again.body["office_hours"],
        json!([
            {"day": 1, "opens": "08:00", "closes": "15:30"},
            {"day": 5, "opens": "08:00", "closes": "11:30"}
        ])
    );
    assert_eq!(
        again.body["social_links"],
        json!([
            {"kind": "facebook", "url": "https://m.facebook.com/desa"},
            {"kind": "youtube", "url": "https://www.youtube.com/@desa"}
        ])
    );
    assert_eq!(again.body["tile_source"], "esri_world_imagery");
    assert_eq!(again.body["service_url"], "https://layanan.example.go.id");

    let entry = sqlx::query!(
        r#"SELECT actor, summary, object_id FROM audit_entries
           WHERE object_type = 'village' AND action = 'update'"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(entry.actor, Some(h.user_id));
    assert_eq!(entry.summary, "Village settings updated");
    assert_eq!(entry.object_id, "1");
    assert_eq!(job_count(&h.pool).await, 1);
}

#[sqlx::test]
async fn unchanged_settings_write_nothing(pool: PgPool) {
    let h = Harness::new(pool).await;
    let logo = h.asset("image", "ready").await;
    let first = h.get_settings().await.body["updated_at"].clone();
    let saved = h.put_settings(&valid(&first, Some(logo))).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let (entries, jobs) = (settings_audits(&h.pool).await, job_count(&h.pool).await);

    let current = h.get_settings().await.body;
    let body = json!({
        "hamlet_term": current["hamlet_term"],
        "region_has_rw": current["region_has_rw"],
        "logo_asset_id": current["logo"]["id"],
        "primary_colour": current["primary_colour"],
        "office": current["office"],
        "office_hours": current["office_hours"],
        "social_links": current["social_links"],
        "tile_source": current["tile_source"],
        "service_url": current["service_url"],
        "updated_at": current["updated_at"],
    });
    let same = h.put_settings(&body).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body, current);
    assert_eq!(settings_audits(&h.pool).await, entries);
    assert_eq!(job_count(&h.pool).await, jobs);
    assert_eq!(
        h.get_settings().await.body["updated_at"],
        current["updated_at"]
    );
}

#[sqlx::test]
async fn empty_contact_strings_are_stored_as_null(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let mut body = valid(&at, None);
    body["office"] =
        json!({"address": "", "postal_code": " ", "phone": "", "email": "", "whatsapp": ""});
    let put = h.put_settings(&body).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(
        put.body["office"],
        json!({"address": null, "postal_code": null, "phone": null, "email": null, "whatsapp": null})
    );
}

#[sqlx::test]
async fn light_colour_is_rejected(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let body = valid(&at, None);
    let light = h
        .put_settings(&with(&body, "primary_colour", json!("#FFD500")))
        .await;
    assert_eq!(
        light.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        light.body
    );
    assert_eq!(codes(&light), one("primary_colour", "colour_contrast"));
    let short = h
        .put_settings(&with(&body, "primary_colour", json!("#06d")))
        .await;
    assert_eq!(short.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(codes(&short), one("primary_colour", "colour_invalid"));
    assert_eq!(job_count(&h.pool).await, 0);
}

#[sqlx::test]
async fn contact_fields_are_validated_together(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let mut body = valid(&at, None);
    body["office"] = json!({
        "address": "x".repeat(301),
        "postal_code": "2838",
        "phone": "12",
        "email": "a@@b",
        "whatsapp": "abc"
    });
    let put = h.put_settings(&body).await;
    assert_eq!(put.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", put.body);
    let mut got = codes(&put);
    got.sort();
    let mut want = vec![
        ("office.address", "text_too_long"),
        ("office.email", "email_invalid"),
        ("office.phone", "phone_invalid"),
        ("office.postal_code", "postal_code_invalid"),
        ("office.whatsapp", "phone_invalid"),
    ]
    .into_iter()
    .map(|(f, c)| (f.to_owned(), c.to_owned()))
    .collect::<Vec<_>>();
    want.sort();
    assert_eq!(got, want);
}

#[sqlx::test]
async fn hamlet_term_is_validated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let put = h
        .put_settings(&with(&valid(&at, None), "hamlet_term", json!("  ")))
        .await;
    assert_eq!(put.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(codes(&put), one("hamlet_term", "hamlet_term_length"));
}

#[sqlx::test]
async fn office_hours_must_be_ordered_and_unique(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let body = valid(&at, None);
    for hours in [
        json!([{"day": 8, "opens": "08:00", "closes": "15:00"}]),
        json!([{"day": 0, "opens": "08:00", "closes": "15:00"}]),
        json!([
            {"day": 2, "opens": "08:00", "closes": "12:00"},
            {"day": 2, "opens": "13:00", "closes": "15:00"}
        ]),
        json!([{"day": 2, "opens": "08:00", "closes": "08:00"}]),
        json!([{"day": 2, "opens": "16:00", "closes": "08:00"}]),
        json!([{"day": 2, "opens": "8:00", "closes": "15:00"}]),
        json!([{"day": 2, "opens": "08:00", "closes": "24:00"}]),
    ] {
        let put = h
            .put_settings(&with(&body, "office_hours", hours.clone()))
            .await;
        assert_eq!(put.status, StatusCode::UNPROCESSABLE_ENTITY, "{hours}");
        assert_eq!(codes(&put), one("office_hours", "hours_invalid"), "{hours}");
    }
}

#[sqlx::test]
async fn social_links_must_match_their_kind(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let body = valid(&at, None);
    for links in [
        json!([{"kind": "instagram", "url": "https://facebook.com/x"}]),
        json!([{"kind": "instagram", "url": "http://instagram.com/x"}]),
        json!([{"kind": "x", "url": "https://notx.com/x"}]),
        json!([{"kind": "x", "url": "https://x.com.evil.com/x"}]),
        json!([
            {"kind": "tiktok", "url": "https://tiktok.com/@a"},
            {"kind": "tiktok", "url": "https://tiktok.com/@b"}
        ]),
    ] {
        let put = h
            .put_settings(&with(&body, "social_links", links.clone()))
            .await;
        assert_eq!(put.status, StatusCode::UNPROCESSABLE_ENTITY, "{links}");
        assert_eq!(
            codes(&put),
            one("social_links", "social_url_invalid"),
            "{links}"
        );
    }
    let ok = h
        .put_settings(&with(
            &body,
            "social_links",
            json!([{"kind": "x", "url": "https://twitter.com/desa"}]),
        ))
        .await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
}

#[sqlx::test]
async fn service_url_must_be_https(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let body = valid(&at, None);
    for url in [
        json!("http://layanan.example.go.id"),
        json!("layanan.example.go.id"),
        json!(format!("https://example.go.id/{}", "a".repeat(500))),
    ] {
        let put = h
            .put_settings(&with(&body, "service_url", url.clone()))
            .await;
        assert_eq!(put.status, StatusCode::UNPROCESSABLE_ENTITY, "{url}");
        assert_eq!(codes(&put), one("service_url", "url_invalid"), "{url}");
    }
    let cleared = h
        .put_settings(&with(&body, "service_url", Value::Null))
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.body);
    assert_eq!(cleared.body["service_url"], Value::Null);
}

#[sqlx::test]
async fn pending_logo_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    for (kind, status) in [
        ("image", "pending"),
        ("image", "failed"),
        ("document", "ready"),
    ] {
        let logo = h.asset(kind, status).await;
        let put = h.put_settings(&valid(&at, Some(logo))).await;
        assert_eq!(put.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", put.body);
        assert_eq!(put.body["code"], "logo_not_ready");
    }
    assert_eq!(job_count(&h.pool).await, 0);
}

#[sqlx::test]
async fn stale_settings_are_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let first = h.put_settings(&valid(&at, None)).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let second = h.put_settings(&valid(&at, None)).await;
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.body["code"], "stale_write");
}

#[sqlx::test]
async fn staleness_is_checked_before_domain_rules(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let first = h.put_settings(&valid(&at, None)).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    // A pending logo would be 422 `logo_not_ready`; the stale token wins.
    let logo = h.asset("image", "pending").await;
    let stale = h.put_settings(&valid(&at, Some(logo))).await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.body);
    assert_eq!(stale.body["code"], "stale_write");
}

#[sqlx::test]
async fn settings_refuse_unknown_fields(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let body = with(&valid(&at, None), "logo", json!(null));
    let put = h.put_settings(&body).await;
    assert_eq!(put.status, StatusCode::BAD_REQUEST, "{}", put.body);
    assert_eq!(put.body["code"], "invalid_json");
    assert_eq!(job_count(&h.pool).await, 0);
}

#[sqlx::test]
async fn profile_edit_does_not_make_settings_stale(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    let profile = h
        .send(
            Request::builder()
                .uri("/api/admin/village/profile")
                .header(header::COOKIE, &h.cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    let saved = h
        .send(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/admin/village/profile")
                .header(header::COOKIE, &h.cookie)
                .header("x-csrf-token", &h.csrf)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"overview": null, "hero_asset_id": null, "vision": null, "missions": [], "rpjmdes": null, "updated_at": profile.body["updated_at"]})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let put = h.put_settings(&valid(&at, None)).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
}

#[sqlx::test]
async fn public_village_carries_settings(pool: PgPool) {
    let h = Harness::new(pool).await;
    let logo = h.asset("image", "ready").await;
    let before = h.public_village().await;
    assert_eq!(before.body["settings"]["hamlet_term"], "Dusun");
    assert_eq!(before.body["settings"]["logo"], Value::Null);
    let at = h.get_settings().await.body["updated_at"].clone();
    let put = h.put_settings(&valid(&at, Some(logo))).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);

    let public = h.public_village().await;
    assert_eq!(public.status, StatusCode::OK);
    let settings = &public.body["settings"];
    assert_eq!(settings["logo"]["id"], logo.to_string());
    assert_eq!(settings["logo"]["variants"][0]["width"], 480);
    assert_eq!(settings["primary_colour"], "#0a5c36");
    assert_eq!(settings["office_hours"][0]["day"], 1);
    assert_eq!(settings["office"]["phone"], "+62 761 123-456");
    assert_eq!(settings.get("updated_at"), None);
}

#[sqlx::test]
async fn settings_need_village_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let at = h.get_settings().await.body["updated_at"].clone();
    // A role without village.manage.
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let hash = auth::password::hash_password(PASSWORD).unwrap();
    sqlx::query!(
        "INSERT INTO users (username, display_name, password_hash, role_id)
         VALUES ('siti', 'Siti', $1, $2)",
        hash,
        role
    )
    .execute(&h.pool)
    .await
    .unwrap();
    let login = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/auth/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"username": "siti", "password": PASSWORD}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let cookie = login.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let bytes = login.into_body().collect().await.unwrap().to_bytes();
    let csrf = serde_json::from_slice::<Value>(&bytes).unwrap()["csrf_token"]
        .as_str()
        .unwrap()
        .to_owned();

    let read = h
        .send(
            Request::builder()
                .uri("/api/admin/village/settings")
                .header(header::COOKIE, &cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(read.status, StatusCode::FORBIDDEN);
    let write = h
        .send(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/admin/village/settings")
                .header(header::COOKIE, &cookie)
                .header("x-csrf-token", &csrf)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(valid(&at, None).to_string()))
                .unwrap(),
        )
        .await;
    assert_eq!(write.status, StatusCode::FORBIDDEN);
    assert_eq!(write.body["code"], "permission_denied");
    let anonymous = h
        .send(
            Request::builder()
                .uri("/api/admin/village/settings")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}
