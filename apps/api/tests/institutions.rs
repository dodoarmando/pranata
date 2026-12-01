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

    async fn institutions(&self) -> Vec<Value> {
        let reply = self
            .send(Method::GET, "/api/admin/institutions", None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body.as_array().unwrap().clone()
    }

    async fn institution(&self, name: &str, members: Value) -> Reply {
        self.send(
            Method::POST,
            "/api/admin/institutions",
            Some(json!({"name": name, "abbreviation": null, "description": null, "members": members})),
        )
        .await
    }

    async fn created(&self, name: &str) -> Value {
        let reply = self.institution(name, json!([])).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }
}

#[allow(clippy::needless_pass_by_value)]
fn update_body(institution: &Value, members: Value) -> Value {
    json!({
        "name": institution["name"],
        "abbreviation": institution["abbreviation"],
        "description": institution["description"],
        "members": members,
        "updated_at": institution["updated_at"],
    })
}

fn member(name: &str, role: &str) -> Value {
    json!({"name": name, "role": role})
}

#[sqlx::test]
async fn members_keep_their_order(pool: PgPool) {
    let h = Harness::new(pool).await;
    let bpd = h.created("BPD").await;
    let id = bpd["id"].as_str().unwrap();
    let members = json!([
        member("Ani", "Ketua"),
        member("Budi", "Wakil"),
        member("Citra", "Anggota")
    ]);
    let reversed = json!([
        member("Citra", "Anggota"),
        member("Budi", "Wakil"),
        member("Ani", "Ketua")
    ]);
    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{id}"),
            Some(update_body(&bpd, members)),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{id}"),
            Some(update_body(&put.body, reversed.clone())),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(put.body["members"], reversed);
    assert_eq!(h.institutions().await[0]["members"], reversed);

    let changes = sqlx::query_scalar!(
        r#"SELECT changes AS "changes!" FROM audit_entries
           WHERE object_type = 'institution' AND action = 'update'
           ORDER BY id DESC LIMIT 1"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert!(
        changes
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["field"] == "members")
    );
    for action in ["create", "update"] {
        let n = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries
               WHERE object_type = 'institution' AND object_id = $1 AND action = $2"#,
            id,
            action
        )
        .fetch_one(&h.pool)
        .await
        .unwrap();
        assert!(n >= 1, "{action}");
    }
}

#[sqlx::test]
async fn stale_institution_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let bpd = h.created("BPD").await;
    let uri = format!("/api/admin/institutions/{}", bpd["id"].as_str().unwrap());
    let first = h
        .send(
            Method::PUT,
            &uri,
            Some(update_body(&bpd, json!([member("Ani", "Ketua")]))),
        )
        .await;
    assert_eq!(first.status, StatusCode::OK);
    let second = h
        .send(Method::PUT, &uri, Some(update_body(&bpd, json!([]))))
        .await;
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.code(), "stale_write");
    assert_eq!(
        h.institutions().await[0]["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[sqlx::test]
async fn institution_names_are_unique(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created("BPD").await;
    let other = h.created("LPM").await;
    let taken = h.institution("bpd", json!([])).await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.code(), "institution_name_taken");
    let mut body = update_body(&other, json!([]));
    body["name"] = json!(" BPD ");
    let rename = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{}", other["id"].as_str().unwrap()),
            Some(body),
        )
        .await;
    assert_eq!(rename.status, StatusCode::CONFLICT);
    assert_eq!(rename.code(), "institution_name_taken");
}

#[sqlx::test]
async fn institution_input_is_validated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let blank = h.institution("  ", json!([])).await;
    assert_eq!(blank.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(blank.body["errors"][0]["code"], "name_length");
    let long = h.institution(&"a".repeat(151), json!([])).await;
    assert_eq!(long.body["errors"][0]["code"], "name_length");
    let many: Vec<Value> = (0..101)
        .map(|i| member(&format!("N{i}"), "Anggota"))
        .collect();
    let many = h.institution("BPD", json!(many)).await;
    assert_eq!(many.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(many.body["errors"][0]["field"], "members");
    assert_eq!(many.body["errors"][0]["code"], "too_many_items");
    let hundred: Vec<Value> = (0..100)
        .map(|i| member(&format!("N{i}"), "Anggota"))
        .collect();
    assert_eq!(
        h.institution("BPD", json!(hundred)).await.status,
        StatusCode::CREATED
    );
    for members in [json!([member(" ", "Ketua")]), json!([member("Ani", "")])] {
        let reply = h.institution("LPM", members).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["errors"][0]["field"], "members");
        assert_eq!(reply.body["errors"][0]["code"], "required");
    }
    assert_eq!(h.institutions().await.len(), 1);
}

#[sqlx::test]
async fn unknown_institution_is_404(pool: PgPool) {
    let h = Harness::new(pool).await;
    let bpd = h.created("BPD").await;
    let missing = Uuid::new_v4();
    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{missing}"),
            Some(update_body(&bpd, json!([]))),
        )
        .await;
    assert_eq!(put.status, StatusCode::NOT_FOUND);
    assert_eq!(put.code(), "institution_not_found");
    let delete = h
        .send(
            Method::DELETE,
            &format!("/api/admin/institutions/{missing}"),
            None,
        )
        .await;
    assert_eq!(delete.status, StatusCode::NOT_FOUND);
    assert_eq!(delete.code(), "institution_not_found");
    let malformed = h
        .send(Method::DELETE, "/api/admin/institutions/nope", None)
        .await;
    assert_eq!(malformed.code(), "institution_not_found");
}

#[sqlx::test]
async fn deleting_removes_members(pool: PgPool) {
    let h = Harness::new(pool).await;
    let bpd = h
        .institution(
            "BPD",
            json!([member("Ani", "Ketua"), member("Budi", "Wakil")]),
        )
        .await;
    assert_eq!(bpd.status, StatusCode::CREATED);
    let id = bpd.id();
    let delete = h
        .send(
            Method::DELETE,
            &format!("/api/admin/institutions/{id}"),
            None,
        )
        .await;
    assert_eq!(delete.status, StatusCode::NO_CONTENT);
    assert_eq!(h.institutions().await, Vec::<Value>::new());
    let left = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM institution_members"#)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
    let audited = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM audit_entries
           WHERE object_type = 'institution' AND object_id = $1 AND action = 'delete'"#,
        id
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(audited, 1);
}

#[sqlx::test]
async fn reorder_needs_the_full_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.created("A").await["id"].as_str().unwrap().to_owned();
    let b = h.created("B").await["id"].as_str().unwrap().to_owned();
    let put = |ids: Value| {
        h.send(
            Method::PUT,
            "/api/admin/institutions/order",
            Some(json!({"ids": ids})),
        )
    };
    for bad in [json!([a]), json!([a, a]), json!([a, b, Uuid::new_v4()])] {
        let reply = put(bad).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "order_mismatch");
    }
    assert_eq!(put(json!([b, a])).await.status, StatusCode::NO_CONTENT);
    let names: Vec<String> = h
        .institutions()
        .await
        .iter()
        .map(|i| i["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["B", "A"]);
}

#[sqlx::test]
async fn unchanged_institution_update_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.institution("BPD", json!([member("Budi", "Ketua")])).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let id = created.id();
    let counts = || async {
        let audits = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries
               WHERE object_type = 'institution' AND action = 'update'"#
        )
        .fetch_one(&h.pool)
        .await
        .unwrap();
        let jobs = sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#
        )
        .fetch_one(&h.pool)
        .await
        .unwrap();
        (audits, jobs)
    };
    let before = counts().await;
    let same = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{id}"),
            Some(update_body(&created.body, created.body["members"].clone())),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body, created.body);
    assert_eq!(counts().await, before);
}

#[sqlx::test]
async fn reorder_is_audited_on_the_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.created("A").await["id"].as_str().unwrap().to_owned();
    let b = h.created("B").await["id"].as_str().unwrap().to_owned();
    let ok = h
        .send(
            Method::PUT,
            "/api/admin/institutions/order",
            Some(json!({"ids": [b, a]})),
        )
        .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
    let entry = sqlx::query!(
        "SELECT object_type, object_id, summary FROM audit_entries
         WHERE action = 'update' AND object_id = 'order'"
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(entry.object_type, "institution");
    assert_eq!(entry.object_id, "order");
    assert_eq!(entry.summary, "Institutions reordered");
}

#[sqlx::test]
async fn institution_writes_enqueue_a_purge_job(pool: PgPool) {
    let h = Harness::new(pool).await;
    let purge_jobs = || async {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#
        )
        .fetch_one(&h.pool)
        .await
        .unwrap()
    };
    let before = purge_jobs().await;
    let bpd = h.created("BPD").await;
    assert_eq!(purge_jobs().await, before + 1);
    let id = bpd["id"].as_str().unwrap().to_owned();
    let other = h.created("LPM").await["id"].as_str().unwrap().to_owned();
    assert_eq!(purge_jobs().await, before + 2);

    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{id}"),
            Some(update_body(&bpd, json!([member("Budi", "Ketua")]))),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(purge_jobs().await, before + 3);
    let order = h
        .send(
            Method::PUT,
            "/api/admin/institutions/order",
            Some(json!({"ids": [other, id]})),
        )
        .await;
    assert_eq!(order.status, StatusCode::NO_CONTENT);
    assert_eq!(purge_jobs().await, before + 4);
    let delete = h
        .send(
            Method::DELETE,
            &format!("/api/admin/institutions/{id}"),
            None,
        )
        .await;
    assert_eq!(delete.status, StatusCode::NO_CONTENT);
    assert_eq!(purge_jobs().await, before + 5);

    // A refused write enqueues nothing.
    let refused = h.institution("LPM", json!([])).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(purge_jobs().await, before + 5);
}

#[sqlx::test]
async fn public_government_lists_institutions_in_order(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.institution(
        "Badan Permusyawaratan Desa",
        json!([member("Ani", "Ketua"), member("Budi", "Wakil")]),
    )
    .await;
    let pkk = h.created("PKK").await;
    h.created("LPM").await;
    let order = h.institutions().await;
    let ids = [&order[2], &order[0], &order[1]].map(|i| i["id"].clone());
    h.send(
        Method::PUT,
        "/api/admin/institutions/order",
        Some(json!({"ids": ids})),
    )
    .await;
    let put = h
        .send(
            Method::PUT,
            &format!("/api/admin/institutions/{}", pkk["id"].as_str().unwrap()),
            Some(json!({"name": "PKK", "abbreviation": " PKK ", "description": "Pemberdayaan", "members": [], "updated_at": pkk["updated_at"]})),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let public = h
        .call(&anonymous(), Method::GET, "/api/public/government", None)
        .await;
    assert_eq!(public.status, StatusCode::OK, "{}", public.body);
    let list = public.body["institutions"].as_array().unwrap();
    let names: Vec<&str> = list.iter().map(|i| i["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["LPM", "Badan Permusyawaratan Desa", "PKK"]);
    assert_eq!(
        list[1]["members"],
        json!([member("Ani", "Ketua"), member("Budi", "Wakil")])
    );
    assert_eq!(list[2]["abbreviation"], "PKK");
    assert_eq!(list[2]["description"], "Pemberdayaan");
    assert!(list[0].get("id").is_none());
}

fn anonymous() -> Session {
    Session {
        cookie: String::new(),
        csrf: String::new(),
    }
}

#[sqlx::test]
async fn institution_routes_need_village_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let bpd = h.created("BPD").await;
    let id = bpd["id"].as_str().unwrap();
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    add_user(&h.pool, "staf", role).await;
    let staff = login(&h.app, "staf").await;
    let body = update_body(&bpd, json!([]));
    let routes = [
        (Method::GET, "/api/admin/institutions".to_owned(), None),
        (
            Method::POST,
            "/api/admin/institutions".to_owned(),
            Some(body.clone()),
        ),
        (
            Method::PUT,
            format!("/api/admin/institutions/{id}"),
            Some(body),
        ),
        (
            Method::DELETE,
            format!("/api/admin/institutions/{id}"),
            None,
        ),
        (
            Method::PUT,
            "/api/admin/institutions/order".to_owned(),
            Some(json!({"ids": [id]})),
        ),
    ];
    for (method, uri, body) in routes {
        let reply = h.call(&staff, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let reply = h.call(&anonymous(), method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert_eq!(h.institutions().await.len(), 1);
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
