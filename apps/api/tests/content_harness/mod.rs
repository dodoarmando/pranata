//! Helpers for the workflow content tests (`tests/content.rs`, `tests/news.rs`).
//! Test-only SQL uses runtime queries so it stays out of `.sqlx/`.

#![allow(dead_code)]

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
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

use crate::common::{self, FixedClock, test_state_with_clock};

pub const PASSWORD: &str = "correct horse battery";
pub const NEWS: &str = "/api/admin/news-posts";
pub const CONTENT: &str = "/api/admin/content";

pub struct Reply {
    pub status: StatusCode,
    pub body: Value,
}

impl Reply {
    pub fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }

    /// The first field error as `(field, code)`.
    pub fn field_error(&self) -> (&str, &str) {
        let error = &self.body["errors"][0];
        (
            error["field"].as_str().unwrap_or_default(),
            error["code"].as_str().unwrap_or_default(),
        )
    }

    pub fn str(&self, key: &str) -> String {
        self.body[key].as_str().unwrap_or_default().to_owned()
    }
}

pub struct Session {
    pub cookie: String,
    pub csrf: String,
}

pub struct Harness {
    pub pool: PgPool,
    pub state: pranata::AppState,
    pub app: Router,
    pub clock: Arc<FixedClock>,
    /// An Administrator: holds every Permission, so a publisher.
    pub admin: Session,
}

/// A one-paragraph rich text document.
pub fn doc(text: &str) -> Value {
    json!({"type": "doc", "content": [
        {"type": "paragraph", "content": [{"type": "text", "text": text}]}
    ]})
}

pub fn post(title: &str, text: &str) -> Value {
    json!({
        "title": title,
        "body": doc(text),
        "category_id": null,
        "cover_asset_id": null,
        "cover_caption": null,
    })
}

impl Harness {
    pub async fn new(pool: PgPool) -> Self {
        let clock = FixedClock::new();
        let state = test_state_with_clock(pool.clone(), clock.clone());
        village::init(
            &pool,
            &VillageCode::parse("14.05.03.2002").unwrap(),
            &SetupChoices::default(),
            None,
        )
        .await
        .unwrap();
        let app = pranata::app(state.clone());
        let role = common::administrator_role(&pool).await;
        add_user(&pool, "budi", role.0).await;
        let admin = login(&app, "budi").await;
        Self {
            pool,
            state,
            app,
            clock,
            admin,
        }
    }

    /// A signed-in User whose Role grants exactly `permissions`.
    pub async fn user_with(&self, username: &str, permissions: &[&str]) -> Session {
        let role: Uuid = sqlx::query_scalar("INSERT INTO roles (name) VALUES ($1) RETURNING id")
            .bind(format!("Peran {username}"))
            .fetch_one(&self.pool)
            .await
            .unwrap();
        for permission in permissions {
            sqlx::query("INSERT INTO role_permissions (role_id, permission) VALUES ($1, $2)")
                .bind(role)
                .bind(*permission)
                .execute(&self.pool)
                .await
                .unwrap();
        }
        add_user(&self.pool, username, role).await;
        login(&self.app, username).await
    }

    /// A User with `content.write` only.
    pub async fn writer(&self) -> Session {
        self.user_with("penulis", &["content.write"]).await
    }

    pub async fn call(
        &self,
        session: &Session,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header(header::COOKIE, &session.cookie);
        if method != Method::GET {
            request = request.header("x-csrf-token", &session.csrf);
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body.to_string())
            }
            None => Body::empty(),
        };
        send(&self.app, request.body(body).unwrap()).await
    }

    /// An anonymous GET, as the public site makes it.
    pub async fn public(&self, uri: &str) -> Reply {
        send(
            &self.app,
            Request::builder().uri(uri).body(Body::empty()).unwrap(),
        )
        .await
    }

    /// Create a News Post as `session`; answers the created post.
    pub async fn create(&self, session: &Session, title: &str, text: &str) -> Value {
        let reply = self
            .call(session, Method::POST, NEWS, Some(post(title, text)))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    /// The News Post as `session` sees it.
    pub async fn news(&self, session: &Session, id: &str) -> Value {
        let reply = self
            .call(session, Method::GET, &format!("{NEWS}/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// Save every field of a News Post, sending `updated_at` as given.
    pub async fn put(
        &self,
        session: &Session,
        id: &str,
        title: &str,
        text: &str,
        updated_at: &Value,
    ) -> Reply {
        let mut body = post(title, text);
        body["updated_at"] = updated_at.clone();
        self.call(session, Method::PUT, &format!("{NEWS}/{id}"), Some(body))
            .await
    }

    /// Run a transition (`submit`, `withdraw`, `publish`, `unpublish`).
    pub async fn transition(
        &self,
        session: &Session,
        id: &str,
        action: &str,
        updated_at: &Value,
    ) -> Reply {
        self.call(
            session,
            Method::POST,
            &format!("{CONTENT}/{id}/{action}"),
            Some(json!({"updated_at": updated_at})),
        )
        .await
    }

    /// Run a transition on the current version of the item; must succeed.
    pub async fn moved(&self, session: &Session, id: &str, action: &str) -> Value {
        let current = self.news(&self.admin, id).await;
        let reply = self
            .transition(session, id, action, &current["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{action}: {}", reply.body);
        reply.body
    }

    /// Publish as the Administrator; answers the summary.
    pub async fn publish(&self, id: &str) -> Value {
        self.moved(&self.admin, id, "publish").await
    }

    /// Change the Slug of an item as the Administrator.
    pub async fn change_slug(&self, id: &str, slug: &str) -> Reply {
        let current = self.news(&self.admin, id).await;
        self.call(
            &self.admin,
            Method::PUT,
            &format!("{CONTENT}/{id}/slug"),
            Some(json!({"slug": slug, "updated_at": current["updated_at"]})),
        )
        .await
    }

    pub async fn purge_jobs(&self) -> i64 {
        sqlx::query_scalar("SELECT count(*) FROM jobs WHERE kind = 'purge_public_cache'")
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }

    /// Audit Entries about one object, optionally of one action.
    pub async fn audits(&self, object_id: &str, action: Option<&str>) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM audit_entries
             WHERE object_id = $1 AND ($2::text IS NULL OR action = $2)",
        )
        .bind(object_id)
        .bind(action)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Insert an image (or document) asset; a ready image gets one variant.
    pub async fn asset(&self, kind: &str, status: &str) -> Uuid {
        let owner: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'budi'")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO media_assets (sha256, kind, mime, original_name, bytes, status, created_by)
             VALUES ($1, $2, 'image/jpeg', 'a.jpg', 10, $3, $4) RETURNING id",
        )
        .bind(Uuid::new_v4().as_bytes().repeat(2))
        .bind(kind)
        .bind(status)
        .bind(owner)
        .fetch_one(&self.pool)
        .await
        .unwrap();
        if status == "ready" && kind == "image" {
            sqlx::query(
                "INSERT INTO media_variants (asset_id, width, path, bytes) VALUES ($1, 480, $2, 10)",
            )
            .bind(id)
            .bind(format!("public/ab/{id}-480.webp"))
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }
}

async fn send(app: &Router, request: Request<Body>) -> Reply {
    let response = app.clone().oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = body.collect().await.unwrap().to_bytes();
    Reply {
        status: parts.status,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    }
}

async fn add_user(pool: &PgPool, username: &str, role: Uuid) {
    let hash = auth::password::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (username, display_name, password_hash, role_id)
         VALUES ($1, $1, $2, $3)",
    )
    .bind(username)
    .bind(hash)
    .bind(role)
    .execute(pool)
    .await
    .unwrap();
}

async fn login(app: &Router, username: &str) -> Session {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"username": username, "password": PASSWORD}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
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
    Session { cookie, csrf }
}
