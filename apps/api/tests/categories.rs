mod common;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{audit_line, audit_log, test_state};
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

impl Reply {
    fn id(&self) -> String {
        self.body["id"].as_str().unwrap().to_owned()
    }

    fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }
}

struct Session {
    cookie: String,
    csrf: String,
}

struct Harness {
    pool: PgPool,
    app: Router,
    admin: Session,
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
        let app = pranata::app(state);
        let role = common::administrator_role(&pool).await;
        add_user(&pool, "budi", role.0).await;
        let admin = login(&app, "budi").await;
        Self { pool, app, admin }
    }

    async fn call(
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
        let response = self
            .app
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn send(&self, method: Method, uri: &str, body: Option<Value>) -> Reply {
        self.call(&self.admin, method, uri, body).await
    }

    async fn list(&self, base: &str) -> Vec<Value> {
        let reply = self.send(Method::GET, base, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body.as_array().unwrap().clone()
    }

    async fn create(&self, base: &str, name: &str) -> Reply {
        self.send(Method::POST, base, Some(json!({"name": name})))
            .await
    }

    async fn created(&self, base: &str, name: &str) -> String {
        let reply = self.create(base, name).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn counts(&self, object_type: &str) -> (i64, i64) {
        let audits = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries WHERE object_type = $1"#,
            object_type
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        let jobs = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        (audits, jobs)
    }
}

const CATEGORIES: &str = "/api/admin/categories";
const CONTACT_CATEGORIES: &str = "/api/admin/contact-categories";

fn anonymous() -> Session {
    Session {
        cookie: String::new(),
        csrf: String::new(),
    }
}

async fn names_are_unique_ignoring_case(pool: PgPool, base: &str, taken_code: &str) {
    let h = Harness::new(pool).await;
    h.created(base, "Pengumuman").await;
    for name in ["pengumuman", "  PENGUMUMAN "] {
        let reply = h.create(base, name).await;
        assert_eq!(reply.status, StatusCode::CONFLICT);
        assert_eq!(reply.code(), taken_code);
    }
    let other = h.created(base, "Kegiatan").await;
    let reply = h
        .send(
            Method::PATCH,
            &format!("{base}/{other}"),
            Some(json!({"name": "PENGUMUMAN"})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), taken_code);
    let blank = h.create(base, "   ").await;
    assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(blank.body["errors"][0]["code"], "name_length");
    let long = h.create(base, &"a".repeat(41)).await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(long.body["errors"][0]["field"], "name");
}

async fn reorder_needs_the_full_list(pool: PgPool, base: &str) {
    let h = Harness::new(pool).await;
    let a = h.created(base, "A").await;
    let b = h.created(base, "B").await;
    let all: Vec<String> = h
        .list(base)
        .await
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect();
    let order = format!("{base}/order");
    let put = |ids: Value| h.send(Method::PUT, &order, Some(json!({"ids": ids})));
    for bad in [json!([a]), json!([a, a]), json!([a, b, Uuid::new_v4()])] {
        let reply = put(bad).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "order_mismatch");
    }
    let mut reversed = all.clone();
    reversed.reverse();
    assert_eq!(put(json!(reversed)).await.status, StatusCode::NO_CONTENT);
    let after = h.list(base).await;
    let ids: Vec<&str> = after.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids, reversed.iter().map(String::as_str).collect::<Vec<_>>());
}

async fn writes_need_content_publish(pool: PgPool, base: &str) {
    let h = Harness::new(pool).await;
    let id = h.created(base, "A").await;
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Penulis') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO role_permissions (role_id, permission) VALUES ($1, 'content.write')",
        role
    )
    .execute(&h.pool)
    .await
    .unwrap();
    add_user(&h.pool, "penulis", role).await;
    let writer = login(&h.app, "penulis").await;
    let plain_role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    add_user(&h.pool, "staf", plain_role).await;
    let staff = login(&h.app, "staf").await;
    let attempts = [
        (Method::POST, base.to_owned(), Some(json!({"name": "B"}))),
        (
            Method::PATCH,
            format!("{base}/{id}"),
            Some(json!({"name": "C"})),
        ),
        (Method::DELETE, format!("{base}/{id}"), None),
        (
            Method::PUT,
            format!("{base}/order"),
            Some(json!({"ids": [id]})),
        ),
    ];
    let reply = h.call(&writer, Method::GET, base, None).await;
    assert_eq!(reply.status, StatusCode::OK);
    for (method, uri, body) in attempts {
        let reply = h.call(&writer, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let reply = h.call(&anonymous(), method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    let reply = h.call(&staff, Method::GET, base, None).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
}

async fn writes_are_audited_and_purge(pool: PgPool, base: &str, object_type: &str) {
    let h = Harness::new(pool).await;
    let (audits, jobs) = h.counts(object_type).await;
    let a = h.created(base, "A").await;
    let b = h.created(base, "B").await;
    assert_eq!(h.counts(object_type).await, (audits + 2, jobs + 2));
    // Renaming to the same trimmed name changes nothing.
    let same = h
        .send(
            Method::PATCH,
            &format!("{base}/{a}"),
            Some(json!({"name": " A "})),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(h.counts(object_type).await, (audits + 2, jobs + 2));
    let renamed = h
        .send(
            Method::PATCH,
            &format!("{base}/{a}"),
            Some(json!({"name": "Alpha"})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    assert_eq!(renamed.body["name"], "Alpha");
    assert_eq!(h.counts(object_type).await, (audits + 3, jobs + 3));
    let current: Vec<String> = h
        .list(base)
        .await
        .iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect();
    // Reordering to the current order changes nothing.
    let order = format!("{base}/order");
    let put = |ids: Vec<String>| h.send(Method::PUT, &order, Some(json!({"ids": ids})));
    assert_eq!(put(current.clone()).await.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts(object_type).await, (audits + 3, jobs + 3));
    let mut reversed = current;
    reversed.reverse();
    assert_eq!(put(reversed).await.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts(object_type).await, (audits + 4, jobs + 4));
    let deleted = h.send(Method::DELETE, &format!("{base}/{b}"), None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts(object_type).await, (audits + 5, jobs + 5));
    let gone = h.send(Method::DELETE, &format!("{base}/{b}"), None).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let malformed = h.send(Method::DELETE, &format!("{base}/nope"), None).await;
    assert_eq!(malformed.status, StatusCode::NOT_FOUND);
    assert_eq!(h.counts(object_type).await, (audits + 5, jobs + 5));
    assert_eq!(
        audit_log(&h.pool).await[1..],
        [
            audit_line("create", object_type, &a, &[]),
            audit_line("create", object_type, &b, &[]),
            audit_line("update", object_type, &a, &["name"]),
            audit_line("update", object_type, "order", &[]),
            audit_line("delete", object_type, &b, &[]),
        ]
    );
}

#[sqlx::test]
async fn umum_exists_and_cannot_be_deleted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let list = h.list(CATEGORIES).await;
    assert_eq!(list[0]["name"], "Umum");
    assert_eq!(list[0]["is_builtin"], true);
    let id = list[0]["id"].as_str().unwrap();
    let reply = h
        .send(Method::DELETE, &format!("{CATEGORIES}/{id}"), None)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "category_builtin");
    let renamed = h
        .send(
            Method::PATCH,
            &format!("{CATEGORIES}/{id}"),
            Some(json!({"name": "Semua"})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["is_builtin"], true);
    let unknown = h
        .send(
            Method::DELETE,
            &format!("{CATEGORIES}/{}", Uuid::new_v4()),
            None,
        )
        .await;
    assert_eq!(unknown.code(), "category_not_found");
    let unknown = h
        .send(
            Method::DELETE,
            &format!("{CONTACT_CATEGORIES}/{}", Uuid::new_v4()),
            None,
        )
        .await;
    assert_eq!(unknown.code(), "contact_category_not_found");
}

#[sqlx::test]
async fn category_names_are_unique_ignoring_case(pool: PgPool) {
    names_are_unique_ignoring_case(pool, CATEGORIES, "category_name_taken").await;
}

#[sqlx::test]
async fn contact_category_names_are_unique_ignoring_case(pool: PgPool) {
    names_are_unique_ignoring_case(pool, CONTACT_CATEGORIES, "contact_category_name_taken").await;
}

#[sqlx::test]
async fn thirty_one_categories_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    // Umum already counts as one.
    for n in 1..30 {
        h.created(CATEGORIES, &format!("Kategori {n}")).await;
    }
    let reply = h.create(CATEGORIES, "Satu lagi").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["errors"][0]["field"], "name");
    assert_eq!(reply.body["errors"][0]["code"], "too_many_items");
    assert_eq!(h.list(CATEGORIES).await.len(), 30);
}

#[sqlx::test]
async fn thirty_one_contact_categories_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    for n in 1..=30 {
        h.created(CONTACT_CATEGORIES, &format!("Kategori {n}"))
            .await;
    }
    let reply = h.create(CONTACT_CATEGORIES, "Satu lagi").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["errors"][0]["code"], "too_many_items");
}

#[sqlx::test]
async fn category_reorder_needs_the_full_list(pool: PgPool) {
    reorder_needs_the_full_list(pool, CATEGORIES).await;
}

#[sqlx::test]
async fn contact_category_reorder_needs_the_full_list(pool: PgPool) {
    reorder_needs_the_full_list(pool, CONTACT_CATEGORIES).await;
}

#[sqlx::test]
async fn category_writes_need_content_publish(pool: PgPool) {
    writes_need_content_publish(pool, CATEGORIES).await;
}

#[sqlx::test]
async fn contact_category_writes_need_content_publish(pool: PgPool) {
    writes_need_content_publish(pool, CONTACT_CATEGORIES).await;
}

#[sqlx::test]
async fn category_writes_are_audited_and_purge(pool: PgPool) {
    writes_are_audited_and_purge(pool, CATEGORIES, "category").await;
}

#[sqlx::test]
async fn contact_category_writes_are_audited_and_purge(pool: PgPool) {
    writes_are_audited_and_purge(pool, CONTACT_CATEGORIES, "contact_category").await;
}

#[sqlx::test]
async fn public_categories_list_in_order_without_a_session(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created(CATEGORIES, "Kegiatan").await;
    let reply = h
        .call(&anonymous(), Method::GET, "/api/public/categories", None)
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let names: Vec<&str> = reply
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Umum", "Kegiatan"]);
    assert!(reply.body[0].get("is_builtin").is_none());
}

async fn add_user(pool: &PgPool, username: &str, role: Uuid) {
    let hash = auth::password::hash_password(PASSWORD).unwrap();
    sqlx::query!(
        "INSERT INTO users (username, display_name, password_hash, role_id)
         VALUES ($1, $1, $2, $3)",
        username,
        hash,
        role
    )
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

/// Later tables point at the lists with `ON DELETE RESTRICT`; a stand-in table
/// shows the violation answers as the in-use conflict.
async fn referenced_label_is_in_use(pool: PgPool, base: &str, table: &str, code: &str) {
    let h = Harness::new(pool).await;
    let id = h.created(base, "Dipakai").await;
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "CREATE TABLE user_of_{table} (label uuid NOT NULL REFERENCES {table} (id) ON DELETE RESTRICT)"
    )))
    .execute(&h.pool)
    .await
    .unwrap();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "INSERT INTO user_of_{table} (label) VALUES ($1)"
    )))
    .bind(Uuid::parse_str(&id).unwrap())
    .execute(&h.pool)
    .await
    .unwrap();
    let reply = h.send(Method::DELETE, &format!("{base}/{id}"), None).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.code(), code);
}

#[sqlx::test]
async fn referenced_category_is_in_use(pool: PgPool) {
    referenced_label_is_in_use(pool, CATEGORIES, "categories", "category_in_use").await;
}

#[sqlx::test]
async fn referenced_contact_category_is_in_use(pool: PgPool) {
    referenced_label_is_in_use(
        pool,
        CONTACT_CATEGORIES,
        "contact_categories",
        "contact_category_in_use",
    )
    .await;
}

#[sqlx::test]
async fn public_categories_are_404_before_setup(pool: PgPool) {
    let app = pranata::app(test_state(pool));
    let request = Request::builder()
        .uri("/api/public/categories")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["code"], "village_not_initialized");
}
