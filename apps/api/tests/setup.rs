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
    ids::{RoleId, UserId},
    region_codes::VillageCode,
    village::{self, SetupChoices},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
/// A village in the bundled dataset, in plain form.
const PLAIN_CODE: &str = "1405032002";
const DOTTED_CODE: &str = "14.05.03.2002";

struct Reply {
    status: StatusCode,
    body: Value,
}

struct Session {
    cookie: String,
    csrf: String,
}

struct Harness {
    pool: PgPool,
    app: Router,
}

impl Harness {
    fn new(pool: PgPool) -> Self {
        let app = pranata::app(test_state(pool.clone()));
        Self { pool, app }
    }

    async fn user(&self, username: &str, role: RoleId) -> UserId {
        let hash = auth::password::hash_password(PASSWORD).unwrap();
        sqlx::query_scalar!(
            r#"INSERT INTO users (username, display_name, password_hash, role_id)
               VALUES ($1, $1, $2, $3) RETURNING id AS "id: UserId""#,
            username,
            hash,
            role.0
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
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

    /// Sign in; returns the session and the sign-in answer.
    async fn login(&self, username: &str) -> (Session, Value) {
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header("x-forwarded-for", "10.0.0.1")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": username, "password": PASSWORD}).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        let csrf = body["csrf_token"].as_str().unwrap().to_owned();
        (Session { cookie, csrf }, body)
    }

    async fn admin(&self) -> (UserId, Session, Value) {
        let role = common::administrator_role(&self.pool).await;
        let id = self.user("admin", role).await;
        let (session, info) = self.login("admin").await;
        (id, session, info)
    }

    async fn call(
        &self,
        method: Method,
        uri: &str,
        session: &Session,
        body: Option<Value>,
    ) -> Reply {
        let builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::COOKIE, &session.cookie)
            .header("x-csrf-token", &session.csrf);
        let request = match body {
            Some(body) => builder
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string())),
            None => builder.body(Body::empty()),
        }
        .unwrap();
        self.send(request).await
    }

    async fn lookup(&self, session: &Session, code: &str) -> Reply {
        self.call(
            Method::GET,
            &format!("/api/admin/setup/village-codes/{code}"),
            session,
            None,
        )
        .await
    }

    async fn setup(&self, session: &Session, code: &str, term: &str, has_rw: bool) -> Reply {
        self.call(
            Method::POST,
            "/api/admin/setup",
            session,
            Some(json!({"code": code, "hamlet_term": term, "region_has_rw": has_rw})),
        )
        .await
    }

    async fn setup_required(&self, session: &Session) -> bool {
        let reply = self.call(Method::GET, "/api/auth/me", session, None).await;
        assert_eq!(reply.status, StatusCode::OK);
        reply.body["setup_required"].as_bool().unwrap()
    }

    async fn create_entries(&self) -> Vec<(Option<uuid::Uuid>, String)> {
        sqlx::query!(
            "SELECT actor, object_type FROM audit_entries
             WHERE action = 'create' AND object_type = 'village'"
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.actor, row.object_type))
        .collect()
    }
}

fn assert_problem(reply: &Reply, status: StatusCode, code: &str) {
    assert_eq!(reply.status, status, "{}", reply.body);
    assert_eq!(reply.body["code"], code, "{}", reply.body);
}

#[sqlx::test]
async fn fresh_installation_requires_setup(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, login) = h.admin().await;
    assert_eq!(login["setup_required"], true);
    assert!(h.setup_required(&session).await);

    let done = h.setup(&session, PLAIN_CODE, "Dusun", true).await;
    assert_eq!(done.status, StatusCode::CREATED, "{}", done.body);
    assert!(!h.setup_required(&session).await);
    let (_, login) = h.login("admin").await;
    assert_eq!(login["setup_required"], false);
}

#[sqlx::test]
async fn lookup_previews_the_village(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, _) = h.admin().await;
    let reply = h.lookup(&session, PLAIN_CODE).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["code"], DOTTED_CODE);
    assert_eq!(reply.body["regency"], "Kabupaten Pelalawan");
    assert_eq!(reply.body["province"], "Riau");
    assert_eq!(reply.body["time_zone"], "Asia/Jakarta");
}

#[sqlx::test]
async fn lookup_rejects_bad_codes(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, _) = h.admin().await;
    let bad = h.lookup(&session, "12345").await;
    assert_problem(&bad, StatusCode::UNPROCESSABLE_ENTITY, "validation_failed");
    assert_eq!(
        bad.body["errors"],
        json!([{"field": "code", "code": "village_code_format"}])
    );
    let unknown = h.lookup(&session, "9999999999").await;
    assert_problem(&unknown, StatusCode::NOT_FOUND, "village_code_unknown");
}

#[sqlx::test]
async fn setup_creates_the_village_with_its_choices(pool: PgPool) {
    let h = Harness::new(pool);
    let (admin, session, _) = h.admin().await;
    let reply = h.setup(&session, PLAIN_CODE, " Banjar ", false).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.body["code"], DOTTED_CODE);
    assert_eq!(reply.body["name"], "Sorek II");

    let row = sqlx::query!("SELECT hamlet_term, region_has_rw FROM village WHERE id = 1")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(row.hamlet_term, "Banjar");
    assert!(!row.region_has_rw);
    assert_eq!(
        h.create_entries().await,
        vec![(Some(admin.0), "village".to_owned())]
    );
}

#[sqlx::test]
async fn setup_validates_before_looking_anything_up(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, _) = h.admin().await;
    let bad_code = h.setup(&session, "12345", "Dusun", true).await;
    assert_eq!(
        bad_code.body["errors"],
        json!([{"field": "code", "code": "village_code_format"}])
    );
    for term in ["   ", "abcdefghijklmnopqrstu"] {
        let reply = h.setup(&session, PLAIN_CODE, term, true).await;
        assert_problem(
            &reply,
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
        );
        assert_eq!(
            reply.body["errors"],
            json!([{"field": "hamlet_term", "code": "hamlet_term_length"}])
        );
    }
    let unknown = h.setup(&session, "9999999999", "Dusun", true).await;
    assert_problem(&unknown, StatusCode::NOT_FOUND, "village_code_unknown");
    assert_eq!(h.create_entries().await, []);
}

#[sqlx::test]
async fn setup_refuses_unknown_fields(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, _) = h.admin().await;
    let reply = h
        .call(
            Method::POST,
            "/api/admin/setup",
            &session,
            Some(json!({
                "code": PLAIN_CODE,
                "hamlet_term": "Dusun",
                "region_has_rw": true,
                "time_zone": "Asia/Jakarta",
            })),
        )
        .await;
    assert_problem(&reply, StatusCode::BAD_REQUEST, "invalid_json");
    assert_eq!(h.create_entries().await, []);
}

#[sqlx::test]
async fn setup_twice_is_409(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, _) = h.admin().await;
    assert_eq!(
        h.setup(&session, PLAIN_CODE, "Dusun", true).await.status,
        StatusCode::CREATED
    );
    let second = h.setup(&session, "1405032003", "Dusun", true).await;
    assert_problem(&second, StatusCode::CONFLICT, "setup_completed");
}

#[sqlx::test]
async fn concurrent_setup_creates_one_village(pool: PgPool) {
    let h = Harness::new(pool);
    let (_, session, _) = h.admin().await;
    let (a, b) = tokio::join!(
        h.setup(&session, PLAIN_CODE, "Dusun", true),
        h.setup(&session, "1405032003", "Banjar", false)
    );
    let mut statuses = [a.status.as_u16(), b.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(h.create_entries().await.len(), 1);
}

#[sqlx::test]
async fn setup_needs_village_manage(pool: PgPool) {
    let h = Harness::new(pool);
    let role = sqlx::query_scalar!(
        r#"INSERT INTO roles (name) VALUES ('Penulis') RETURNING id AS "id: RoleId""#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO role_permissions (role_id, permission) VALUES ($1, 'content.write')",
        role.0
    )
    .execute(&h.pool)
    .await
    .unwrap();
    h.user("budi", role).await;
    let (session, _) = h.login("budi").await;

    assert_problem(
        &h.lookup(&session, PLAIN_CODE).await,
        StatusCode::FORBIDDEN,
        "permission_denied",
    );
    assert_problem(
        &h.setup(&session, PLAIN_CODE, "Dusun", true).await,
        StatusCode::FORBIDDEN,
        "permission_denied",
    );
    assert_eq!(h.create_entries().await, []);
}

#[sqlx::test]
async fn cli_init_still_works(pool: PgPool) {
    let code = VillageCode::parse(DOTTED_CODE).unwrap();
    let profile = village::init(&pool, &code, &SetupChoices::default(), None)
        .await
        .unwrap();
    assert_eq!(profile.name, "Sorek II");
    let row = sqlx::query!("SELECT hamlet_term, region_has_rw FROM village WHERE id = 1")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(row.hamlet_term, "Dusun");
    assert!(row.region_has_rw);
}
