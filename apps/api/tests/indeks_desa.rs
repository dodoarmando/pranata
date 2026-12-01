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

impl Reply {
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

    async fn editions(&self) -> Vec<Value> {
        let reply = self.send(Method::GET, "/api/admin/indeks-desa", None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body.as_array().unwrap().clone()
    }

    async fn edition(&self, year: i64, score: i64, dimensions: Value) -> Reply {
        self.send(
            Method::POST,
            "/api/admin/indeks-desa",
            Some(edition_body(year, score, dimensions)),
        )
        .await
    }

    async fn created(&self, year: i64, score: i64) -> Value {
        let reply = self.edition(year, score, json!([])).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    async fn purge_jobs(&self) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn audit_count(&self, action: &str) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries
               WHERE object_type = 'indeks_desa_edition' AND action = $1"#,
            action
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

#[allow(clippy::needless_pass_by_value)]
fn edition_body(year: i64, score: i64, dimensions: Value) -> Value {
    json!({"year": year, "score_units": score, "status": "developing", "dimensions": dimensions})
}

fn dimension(name: &str, score: i64) -> Value {
    json!({"dimension": name, "score_units": score})
}

#[sqlx::test]
async fn scale_follows_the_year(pool: PgPool) {
    let h = Harness::new(pool).await;
    let idm = h.created(2023, 7142).await;
    let current = h.created(2024, 7248).await;
    assert_eq!(idm["scale"], "idm");
    assert_eq!(current["scale"], "indeks_desa");
    let list = h.editions().await;
    let years: Vec<i64> = list.iter().map(|e| e["year"].as_i64().unwrap()).collect();
    assert_eq!(years, [2024, 2023]);
}

#[sqlx::test]
async fn idm_edition_rejects_indeks_desa_dimensions(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h
        .edition(2023, 7142, json!([dimension("basic_services", 5000)]))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["errors"][0]["field"], "dimensions");
    assert_eq!(reply.body["errors"][0]["code"], "dimension_invalid");
    let reply = h
        .edition(2025, 7248, json!([dimension("social_resilience", 5000)]))
        .await;
    assert_eq!(reply.body["errors"][0]["code"], "dimension_invalid");
    let reply = h
        .edition(
            2025,
            7248,
            json!([dimension("social", 5000), dimension("social", 6000)]),
        )
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["errors"][0]["code"], "duplicate");
    assert_eq!(h.editions().await.len(), 0);
}

#[sqlx::test]
async fn dimensions_come_back_in_the_scale_order(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h
        .edition(
            2025,
            7248,
            json!([
                dimension("governance", 9000),
                dimension("basic_services", 5000)
            ]),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(
        reply.body["dimensions"],
        json!([
            dimension("basic_services", 5000),
            dimension("governance", 9000)
        ])
    );
}

#[sqlx::test]
async fn scores_stay_in_range(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h.edition(2025, 10_001, json!([])).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.body["errors"][0]["field"], "score_units");
    assert_eq!(reply.body["errors"][0]["code"], "score_invalid");
    let reply = h.edition(2025, -1, json!([])).await;
    assert_eq!(reply.body["errors"][0]["code"], "score_invalid");
    let reply = h
        .edition(2025, 7248, json!([dimension("social", 10_001)]))
        .await;
    assert_eq!(reply.body["errors"][0]["field"], "dimensions");
    assert_eq!(reply.body["errors"][0]["code"], "score_invalid");
    let reply = h.edition(2014, 5000, json!([])).await;
    assert_eq!(reply.body["errors"][0]["field"], "year");
    assert_eq!(reply.body["errors"][0]["code"], "year_invalid");
    let reply = h.edition(2101, 5000, json!([])).await;
    assert_eq!(reply.body["errors"][0]["code"], "year_invalid");
    assert_eq!(h.created(2025, 10_000).await["score_units"], 10_000);
    assert_eq!(h.created(2024, 0).await["score_units"], 0);
}

#[sqlx::test]
async fn one_edition_per_year(pool: PgPool) {
    let h = Harness::new(pool).await;
    let first = h.created(2024, 7000).await;
    let reply = h.edition(2024, 7100, json!([])).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.code(), "edition_year_taken");
    let other = h.created(2025, 7100).await;
    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/indeks-desa/{}", other["id"].as_str().unwrap()),
            Some(update_body(&other, 2024, 7100, json!([]))),
        )
        .await;
    assert_eq!(put.status, StatusCode::CONFLICT, "{}", put.body);
    assert_eq!(put.code(), "edition_year_taken");
    assert_eq!(first["year"], 2024);
    assert_eq!(h.editions().await.len(), 2);
}

fn update_body(edition: &Value, year: i64, score: i64, dimensions: Value) -> Value {
    let mut body = edition_body(year, score, dimensions);
    body["updated_at"] = edition["updated_at"].clone();
    body
}

#[sqlx::test]
async fn an_update_replaces_the_dimensions_and_guards_stale_writes(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h
        .edition(
            2025,
            7248,
            json!([dimension("social", 5000), dimension("economy", 6000)]),
        )
        .await
        .body;
    let id = created["id"].as_str().unwrap();
    let uri = format!("/api/admin/indeks-desa/{id}");
    let put = h
        .send(
            Method::PUT,
            &uri,
            Some(update_body(
                &created,
                2025,
                7300,
                json!([dimension("economy", 6100)]),
            )),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(put.body["score_units"], 7300);
    assert_eq!(put.body["dimensions"], json!([dimension("economy", 6100)]));
    let stale = h
        .send(
            Method::PUT,
            &uri,
            Some(update_body(&created, 2025, 7400, json!([]))),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.body);
    assert_eq!(stale.code(), "stale_write");
    // Moving the year across 2024 swaps the scale, so the dimensions must follow.
    let moved = h
        .send(
            Method::PUT,
            &uri,
            Some(update_body(
                &put.body,
                2023,
                7300,
                json!([dimension("economy", 6100)]),
            )),
        )
        .await;
    assert_eq!(
        moved.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        moved.body
    );
    assert_eq!(moved.body["errors"][0]["code"], "dimension_invalid");
    let moved = h
        .send(
            Method::PUT,
            &uri,
            Some(update_body(
                &put.body,
                2023,
                7300,
                json!([dimension("social_resilience", 6100)]),
            )),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    assert_eq!(moved.body["scale"], "idm");
    let missing = h
        .send(
            Method::PUT,
            &format!("/api/admin/indeks-desa/{}", Uuid::new_v4()),
            Some(update_body(&moved.body, 2023, 1, json!([]))),
        )
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.code(), "edition_not_found");
}

fn field_errors(reply: &Reply) -> Value {
    reply.body["errors"].clone()
}

#[sqlx::test]
async fn leftover_score_after_scale_swap_is_dimension_invalid(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h
        .edition(2025, 7248, json!([dimension("economy", 6100)]))
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let uri = format!(
        "/api/admin/indeks-desa/{}",
        created.body["id"].as_str().unwrap()
    );
    // 2023 is on the IDM scale, which has no `economy`.
    let moved = h
        .send(
            Method::PUT,
            &uri,
            Some(update_body(
                &created.body,
                2023,
                7248,
                json!([dimension("economy", 6100)]),
            )),
        )
        .await;
    assert_eq!(
        moved.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        moved.body
    );
    assert_eq!(
        field_errors(&moved),
        json!([{"field": "dimensions", "code": "dimension_invalid"}])
    );
    let stored = &h.editions().await[0];
    assert_eq!(stored["year"], 2025);
    assert_eq!(stored["dimensions"], json!([dimension("economy", 6100)]));
}

#[sqlx::test]
async fn unknown_status_is_a_field_error(pool: PgPool) {
    let h = Harness::new(pool).await;
    let mut body = edition_body(2025, 7248, json!([]));
    body["status"] = json!("legendary");
    let create = h
        .send(Method::POST, "/api/admin/indeks-desa", Some(body))
        .await;
    assert_eq!(
        create.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        create.body
    );
    assert_eq!(create.code(), "validation_failed");
    assert_eq!(
        field_errors(&create),
        json!([{"field": "status", "code": "invalid"}])
    );

    let created = h.created(2025, 7248).await;
    let mut body = update_body(&created, 2025, 7248, json!([]));
    body["status"] = json!("legendary");
    let update = h
        .send(
            Method::PUT,
            &format!("/api/admin/indeks-desa/{}", created["id"].as_str().unwrap()),
            Some(body),
        )
        .await;
    assert_eq!(update.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        field_errors(&update),
        json!([{"field": "status", "code": "invalid"}])
    );
    assert_eq!(h.editions().await[0]["status"], "developing");
}

#[sqlx::test]
async fn unknown_dimension_is_dimension_invalid(pool: PgPool) {
    let h = Harness::new(pool).await;
    let create = h
        .edition(2025, 7248, json!([dimension("charisma", 5000)]))
        .await;
    assert_eq!(
        create.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        create.body
    );
    assert_eq!(create.code(), "validation_failed");
    assert_eq!(
        field_errors(&create),
        json!([{"field": "dimensions", "code": "dimension_invalid"}])
    );

    let created = h.created(2025, 7248).await;
    let update = h
        .send(
            Method::PUT,
            &format!("/api/admin/indeks-desa/{}", created["id"].as_str().unwrap()),
            Some(update_body(
                &created,
                2025,
                7248,
                json!([dimension("charisma", 5000)]),
            )),
        )
        .await;
    assert_eq!(update.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        field_errors(&update),
        json!([{"field": "dimensions", "code": "dimension_invalid"}])
    );
    assert_eq!(h.editions().await[0]["dimensions"], json!([]));
}

#[sqlx::test]
async fn unchanged_edition_update_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h
        .edition(2025, 7248, json!([dimension("economy", 6100)]))
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let (audits, jobs) = (h.audit_count("update").await, h.purge_jobs().await);
    let same = h
        .send(
            Method::PUT,
            &format!(
                "/api/admin/indeks-desa/{}",
                created.body["id"].as_str().unwrap()
            ),
            Some(update_body(
                &created.body,
                2025,
                7248,
                json!([dimension("economy", 6100)]),
            )),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body, created.body);
    assert_eq!(h.audit_count("update").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn public_change_compares_same_scale_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created(2023, 7142).await;
    h.created(2024, 6891).await;
    h.created(2025, 7248).await;
    let reply = h
        .call(&anonymous(), Method::GET, "/api/public/indeks-desa", None)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let list = reply.body.as_array().unwrap();
    let years: Vec<i64> = list.iter().map(|e| e["year"].as_i64().unwrap()).collect();
    assert_eq!(years, [2025, 2024, 2023]);
    assert_eq!(list[0]["change_units"], 357);
    assert!(list[1]["change_units"].is_null());
    assert!(list[2]["change_units"].is_null());
    assert!(list[0].get("id").is_none());
    // A gap year has no previous edition to compare with.
    h.created(2027, 7300).await;
    let reply = h
        .call(&anonymous(), Method::GET, "/api/public/indeks-desa", None)
        .await;
    assert!(reply.body[0]["change_units"].is_null());
}

#[sqlx::test]
async fn editions_are_audited_and_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let mut purges = h.purge_jobs().await;
    let created = h.created(2025, 7248).await;
    purges += 1;
    assert_eq!(h.purge_jobs().await, purges);
    let id = created["id"].as_str().unwrap();
    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/indeks-desa/{id}"),
            Some(update_body(
                &created,
                2025,
                7300,
                json!([dimension("social", 5000)]),
            )),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    purges += 1;
    assert_eq!(h.purge_jobs().await, purges);
    let changes = sqlx::query_scalar!(
        r#"SELECT changes AS "changes!" FROM audit_entries
           WHERE object_type = 'indeks_desa_edition' AND action = 'update'"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    let fields: Vec<&str> = changes
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap())
        .collect();
    assert!(fields.contains(&"score_units") && fields.contains(&"dimensions"));
    let gone = h
        .send(
            Method::DELETE,
            &format!("/api/admin/indeks-desa/{id}"),
            None,
        )
        .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    purges += 1;
    assert_eq!(h.purge_jobs().await, purges);
    assert_eq!(h.editions().await.len(), 0);
    let again = h
        .send(
            Method::DELETE,
            &format!("/api/admin/indeks-desa/{id}"),
            None,
        )
        .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    assert_eq!(again.code(), "edition_not_found");
    // A failed write enqueues nothing.
    assert_eq!(h.purge_jobs().await, purges);
    for action in ["create", "update", "delete"] {
        assert_eq!(h.audit_count(action).await, 1, "{action}");
    }
}

#[sqlx::test]
async fn edition_routes_need_village_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.created(2025, 7248).await;
    let id = created["id"].as_str().unwrap();
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    add_user(&h.pool, "staf", role).await;
    let staff = login(&h.app, "staf").await;
    let body = update_body(&created, 2025, 7248, json!([]));
    let routes = [
        (Method::GET, "/api/admin/indeks-desa".to_owned(), None),
        (
            Method::POST,
            "/api/admin/indeks-desa".to_owned(),
            Some(body.clone()),
        ),
        (
            Method::PUT,
            format!("/api/admin/indeks-desa/{id}"),
            Some(body),
        ),
        (Method::DELETE, format!("/api/admin/indeks-desa/{id}"), None),
    ];
    for (method, uri, body) in routes {
        let reply = h.call(&staff, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let reply = h.call(&anonymous(), method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert_eq!(h.editions().await.len(), 1);
}

fn anonymous() -> Session {
    Session {
        cookie: String::new(),
        csrf: String::new(),
    }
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
