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

    async fn hamlet(&self, name: &str) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/admin/region/hamlets",
                Some(json!({"name": name})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn positions(&self) -> Vec<Value> {
        let reply = self.send(Method::GET, "/api/admin/positions", None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body.as_array().unwrap().clone()
    }

    async fn position_reply(&self, body: Value) -> Reply {
        self.send(Method::POST, "/api/admin/positions", Some(body))
            .await
    }

    async fn head_position(&self, hamlet: &str) -> String {
        let reply = self
            .position_reply(json!({"kind": "hamlet_head", "hamlet_id": hamlet}))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn other_position(&self, name: &str) -> String {
        let reply = self
            .position_reply(json!({"kind": "other", "name": name}))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn position_action(&self, id: &str, action: &str) -> Reply {
        self.send(
            Method::POST,
            &format!("/api/admin/positions/{id}/{action}"),
            None,
        )
        .await
    }

    async fn official_reply(&self, body: Value) -> Reply {
        self.send(Method::POST, "/api/admin/officials", Some(body))
            .await
    }

    async fn official(&self, name: &str) -> String {
        let reply = self
            .official_reply(json!({"name": name, "nipd": null, "photo_asset_id": null}))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn official_action(&self, id: &str, action: &str) -> Reply {
        self.send(
            Method::POST,
            &format!("/api/admin/officials/{id}/{action}"),
            None,
        )
        .await
    }

    /// Stand-in for Task 10: an Official starts holding a Position.
    async fn hold(&self, position: &str, official: &str) {
        sqlx::query!(
            "INSERT INTO tenures (position_id, official_id, kind, starts_on)
             VALUES ($1::text::uuid, $2::text::uuid, 'definitive', '2026-01-01')",
            position,
            official
        )
        .execute(&self.pool)
        .await
        .unwrap();
    }

    async fn asset(&self, status: &str) -> Uuid {
        let sha = Uuid::new_v4().as_bytes().repeat(2);
        sqlx::query_scalar!(
            "INSERT INTO media_assets (sha256, kind, mime, original_name, bytes, status, created_by)
             VALUES ($1, 'image', 'image/jpeg', 'a.jpg', 10, $2,
                     (SELECT id FROM users LIMIT 1))
             RETURNING id",
            sha,
            status,
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn set_term(&self, term: &str) {
        let settings = self
            .send(Method::GET, "/api/admin/village/settings", None)
            .await
            .body;
        let body = json!({
            "hamlet_term": term,
            "region_has_rw": settings["region_has_rw"],
            "logo_asset_id": null,
            "primary_colour": null,
            "office": {"address": null, "postal_code": null, "phone": null, "email": null, "whatsapp": null},
            "office_hours": [],
            "social_links": [],
            "tile_source": "openstreetmap",
            "service_url": null,
            "updated_at": settings["updated_at"],
        });
        let reply = self
            .send(Method::PUT, "/api/admin/village/settings", Some(body))
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    async fn audit_count(&self, object_type: &str, action: &str) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries
               WHERE object_type = $1 AND action = $2"#,
            object_type,
            action
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn purge_jobs(&self) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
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

fn titles(positions: &[Value]) -> Vec<&str> {
    positions
        .iter()
        .map(|p| p["title"].as_str().unwrap())
        .collect()
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .map(std::borrow::Cow::into_owned)
}

#[sqlx::test]
async fn village_head_position_exists_and_stays_active(pool: PgPool) {
    let h = Harness::new(pool).await;
    let positions = h.positions().await;
    assert_eq!(positions.len(), 1);
    assert_eq!(positions[0]["kind"], "village_head");
    assert_eq!(positions[0]["title"], "Kepala Desa");
    assert_eq!(positions[0]["is_active"], true);
    assert!(positions[0]["current"].is_null());
    let id = positions[0]["id"].as_str().unwrap();
    let reply = h.position_action(id, "deactivate").await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "position_builtin");
    // Its name is editable, because some regions use another title.
    let renamed = h
        .send(
            Method::PATCH,
            &format!("/api/admin/positions/{id}"),
            Some(json!({"name": "  Petinggi "})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["title"], "Petinggi");
    // It cannot be created again.
    let again = h.position_reply(json!({"kind": "village_head"})).await;
    assert_eq!(again.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(again.body["errors"][0]["field"], "kind");
    assert_eq!(again.body["errors"][0]["code"], "position_kind_invalid");
}

#[sqlx::test]
async fn hamlet_head_title_follows_the_hamlet_and_term(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("I Cikadu").await;
    let id = h.head_position(&hamlet).await;
    let created = h.positions().await;
    assert_eq!(titles(&created), ["Kepala Desa", "Kepala Dusun I Cikadu"]);
    assert_eq!(created[1]["id"], id);
    assert!(created[1]["name"].is_null());
    assert_eq!(created[1]["hamlet"]["id"], hamlet);
    assert_eq!(created[1]["hamlet"]["name"], "I Cikadu");

    let renamed = h
        .send(
            Method::PATCH,
            &format!("/api/admin/region/units/{hamlet}"),
            Some(json!({"name": "I Mekar"})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    h.set_term("Banjar").await;
    assert_eq!(
        titles(&h.positions().await),
        ["Kepala Desa", "Kepala Banjar I Mekar"]
    );

    // The title is derived, so it cannot be set.
    let reply = h
        .send(
            Method::PATCH,
            &format!("/api/admin/positions/{id}"),
            Some(json!({"name": "Ketua"})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["errors"][0]["field"], "name");
    assert_eq!(reply.body["errors"][0]["code"], "position_name_derived");
}

#[sqlx::test]
async fn one_head_position_per_hamlet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    h.head_position(&hamlet).await;
    let again = h
        .position_reply(json!({"kind": "hamlet_head", "hamlet_id": hamlet}))
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.code(), "hamlet_has_head_position");

    // Only an active Hamlet that exists can have a head.
    for hamlet_id in [json!(Uuid::new_v4()), json!(null)] {
        let reply = h
            .position_reply(json!({"kind": "hamlet_head", "hamlet_id": hamlet_id}))
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["errors"][0]["field"], "hamlet_id");
        assert_eq!(reply.body["errors"][0]["code"], "hamlet_not_found");
    }
    let inactive = h.hamlet("B").await;
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{inactive}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    let reply = h
        .position_reply(json!({"kind": "hamlet_head", "hamlet_id": inactive}))
        .await;
    assert_eq!(reply.body["errors"][0]["code"], "hamlet_not_found");
    assert_eq!(h.positions().await.len(), 2);
}

#[sqlx::test]
async fn position_names_are_unique_ignoring_case(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.other_position("Sekretaris Desa").await;
    for name in ["sekretaris desa", " SEKRETARIS DESA ", "kepala desa"] {
        let reply = h
            .position_reply(json!({"kind": "other", "name": name}))
            .await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{name}");
        assert_eq!(reply.code(), "position_name_taken");
    }
    let other = h.other_position("Bendahara").await;
    let reply = h
        .send(
            Method::PATCH,
            &format!("/api/admin/positions/{other}"),
            Some(json!({"name": "sekretaris DESA"})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "position_name_taken");
    // Keeping its own name, differently cased, is fine.
    let reply = h
        .send(
            Method::PATCH,
            &format!("/api/admin/positions/{id}"),
            Some(json!({"name": "SEKRETARIS DESA"})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    // A name is needed and bounded.
    for name in [json!(null), json!("  "), json!("x".repeat(101))] {
        let reply = h
            .position_reply(json!({"kind": "other", "name": name}))
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["errors"][0]["code"], "name_length");
    }
}

#[sqlx::test]
async fn positions_and_officials_cannot_be_deleted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let position = h.other_position("Sekretaris").await;
    let official = h.official("Siti").await;
    // Runtime SQL on purpose: the statements run under `SET LOCAL ROLE`.
    for statement in [
        "DELETE FROM officials",
        "DELETE FROM positions",
        "DELETE FROM tenures",
        "TRUNCATE officials, positions, tenures",
    ] {
        let mut tx = h.pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE pranata_app")
            .execute(&mut *tx)
            .await
            .unwrap();
        let err = sqlx::query(statement).execute(&mut *tx).await.unwrap_err();
        assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{statement}");
    }
    for (uri, kind) in [
        (format!("/api/admin/positions/{position}"), "position"),
        (format!("/api/admin/officials/{official}"), "official"),
    ] {
        let reply = h.send(Method::DELETE, &uri, None).await;
        assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED, "{kind}");
    }
}

#[sqlx::test]
async fn hamlet_with_a_head_position_is_in_use(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let id = h.head_position(&hamlet).await;
    let reply = h
        .send(
            Method::DELETE,
            &format!("/api/admin/region/units/{hamlet}"),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "region_unit_in_use");

    // A head Position of an inactive Hamlet cannot come back before it.
    assert_eq!(
        h.position_action(&id, "deactivate").await.status,
        StatusCode::OK
    );
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let reply = h.position_action(&id, "reactivate").await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "region_parent_inactive");
    let on = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/reactivate"),
            None,
        )
        .await;
    assert_eq!(on.status, StatusCode::OK);
    let reply = h.position_action(&id, "reactivate").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["is_active"], true);
}

#[sqlx::test]
async fn held_positions_and_officials_cannot_be_deactivated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let head = h.head_position(&hamlet).await;
    let post = h.other_position("Sekretaris").await;
    let siti = h.official("Siti").await;
    let budi = h.official("Budi").await;
    h.hold(&head, &siti).await;
    h.hold(&post, &budi).await;

    let reply = h.position_action(&post, "deactivate").await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "position_has_active_tenure");
    let reply = h.official_action(&siti, "deactivate").await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "official_has_active_tenure");
    // The Hamlet cannot go while its head Position is held.
    let reply = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/deactivate"),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "position_has_active_tenure");

    // Once the Tenures end, all three can be deactivated.
    sqlx::query!("UPDATE tenures SET ends_on = '2026-06-30'")
        .execute(&h.pool)
        .await
        .unwrap();
    assert_eq!(
        h.position_action(&post, "deactivate").await.status,
        StatusCode::OK
    );
    assert_eq!(
        h.official_action(&siti, "deactivate").await.status,
        StatusCode::OK
    );
    let reply = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/deactivate"),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[sqlx::test]
async fn official_photo_must_be_ready(pool: PgPool) {
    let h = Harness::new(pool).await;
    let pending = h.asset("pending").await;
    for photo in [json!(pending), json!(Uuid::new_v4())] {
        let reply = h
            .official_reply(json!({"name": "Siti", "nipd": null, "photo_asset_id": photo}))
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{photo}");
        assert_eq!(reply.code(), "photo_not_ready");
    }
    let official = h.official("Siti").await;
    let reply = h
        .send(
            Method::PATCH,
            &format!("/api/admin/officials/{official}"),
            Some(json!({"name": "Siti", "nipd": null, "photo_asset_id": pending})),
        )
        .await;
    assert_eq!(reply.code(), "photo_not_ready");

    let ready = h.asset("ready").await;
    sqlx::query!(
        "INSERT INTO media_variants (asset_id, width, path, bytes)
         VALUES ($1, 480, $2, 10)",
        ready,
        format!("public/ab/{ready}-480.webp"),
    )
    .execute(&h.pool)
    .await
    .unwrap();
    let reply = h
        .send(
            Method::PATCH,
            &format!("/api/admin/officials/{official}"),
            Some(json!({"name": " Siti Aminah ", "nipd": " 1234 ", "photo_asset_id": ready})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["name"], "Siti Aminah");
    assert_eq!(reply.body["nipd"], "1234");
    assert_eq!(reply.body["photo"]["id"], ready.to_string());
    assert_eq!(reply.body["positions"], json!([]));
}

#[sqlx::test]
async fn officials_are_validated_and_listed_active_first(pool: PgPool) {
    let h = Harness::new(pool).await;
    for body in [
        json!({"name": " ", "nipd": null, "photo_asset_id": null}),
        json!({"name": "x".repeat(101), "nipd": null, "photo_asset_id": null}),
    ] {
        let reply = h.official_reply(body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.body["errors"][0]["code"], "name_length");
    }
    let reply = h
        .official_reply(json!({"name": "A", "nipd": "9".repeat(31), "photo_asset_id": null}))
        .await;
    assert_eq!(reply.body["errors"][0]["field"], "nipd");
    assert_eq!(reply.body["errors"][0]["code"], "text_too_long");

    let zed = h.official("Zed").await;
    h.official("bima").await;
    h.official("Andi").await;
    assert_eq!(
        h.official_action(&zed, "deactivate").await.status,
        StatusCode::OK
    );
    let list = h.send(Method::GET, "/api/admin/officials", None).await;
    let names: Vec<&str> = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Andi", "bima", "Zed"]);
    assert_eq!(list.body[2]["is_active"], false);
    let reply = h.official_action(&zed, "reactivate").await;
    assert_eq!(reply.body["is_active"], true);
    let missing = h
        .official_action(&Uuid::new_v4().to_string(), "deactivate")
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.code(), "official_not_found");
    let missing = h.position_action("nonsense", "deactivate").await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.code(), "position_not_found");
}

#[sqlx::test]
async fn user_manage_may_list_officials(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.official("Siti").await;
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Pengelola') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    sqlx::query!(
        "INSERT INTO role_permissions (role_id, permission) VALUES ($1, 'user.manage')",
        role
    )
    .execute(&h.pool)
    .await
    .unwrap();
    add_user(&h.pool, "siti", role).await;
    let manager = login(&h.app, "siti").await;
    let list = h
        .call(&manager, Method::GET, "/api/admin/officials", None)
        .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.body.as_array().unwrap().len(), 1);
    let create = h
        .call(
            &manager,
            Method::POST,
            "/api/admin/officials",
            Some(json!({"name": "Budi", "nipd": null, "photo_asset_id": null})),
        )
        .await;
    assert_eq!(create.status, StatusCode::FORBIDDEN);
    assert_eq!(create.code(), "permission_denied");
    let positions = h
        .call(&manager, Method::GET, "/api/admin/positions", None)
        .await;
    assert_eq!(positions.status, StatusCode::FORBIDDEN);
}

#[sqlx::test]
async fn government_routes_need_village_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let position = h.other_position("Sekretaris").await;
    let official = h.official("Siti").await;
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    add_user(&h.pool, "staf", role).await;
    let staff = login(&h.app, "staf").await;
    let anonymous = Session {
        cookie: String::new(),
        csrf: String::new(),
    };
    let person = json!({"name": "B", "nipd": null, "photo_asset_id": null});
    let routes = [
        (Method::GET, "/api/admin/positions".to_owned(), None),
        (
            Method::POST,
            "/api/admin/positions".to_owned(),
            Some(json!({"kind": "other", "name": "B"})),
        ),
        (
            Method::PATCH,
            format!("/api/admin/positions/{position}"),
            Some(json!({"name": "B"})),
        ),
        (
            Method::POST,
            format!("/api/admin/positions/{position}/deactivate"),
            None,
        ),
        (
            Method::POST,
            format!("/api/admin/positions/{position}/reactivate"),
            None,
        ),
        (
            Method::PUT,
            "/api/admin/positions/order".to_owned(),
            Some(json!({"ids": [position]})),
        ),
        (Method::GET, "/api/admin/officials".to_owned(), None),
        (
            Method::POST,
            "/api/admin/officials".to_owned(),
            Some(person.clone()),
        ),
        (
            Method::PATCH,
            format!("/api/admin/officials/{official}"),
            Some(person),
        ),
        (
            Method::POST,
            format!("/api/admin/officials/{official}/deactivate"),
            None,
        ),
        (
            Method::POST,
            format!("/api/admin/officials/{official}/reactivate"),
            None,
        ),
    ];
    for (method, uri, body) in routes {
        let reply = h.call(&staff, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let reply = h.call(&anonymous, method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}

#[sqlx::test]
async fn reorder_needs_the_full_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.positions().await[0]["id"].as_str().unwrap().to_owned();
    let a = h.other_position("A").await;
    let b = h.other_position("B").await;
    let put = |ids: Value| {
        h.send(
            Method::PUT,
            "/api/admin/positions/order",
            Some(json!({"ids": ids})),
        )
    };
    for ids in [
        json!([a, b]),
        json!([head, a, b, b]),
        json!([head, a, Uuid::new_v4()]),
    ] {
        let reply = put(ids).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "order_mismatch");
    }
    assert_eq!(
        put(json!([b, head, a])).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(titles(&h.positions().await), ["B", "Kepala Desa", "A"]);
    // A Position added later goes last.
    h.other_position("C").await;
    assert_eq!(titles(&h.positions().await), ["B", "Kepala Desa", "A", "C"]);
}

#[sqlx::test]
async fn unchanged_position_and_official_updates_are_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let post = h.other_position("Bendahara").await;
    let official = h.official("Siti").await;
    let (position_audits, official_audits, jobs) = (
        h.audit_count("position", "update").await,
        h.audit_count("official", "update").await,
        h.purge_jobs().await,
    );
    let renamed = h
        .send(
            Method::PATCH,
            &format!("/api/admin/positions/{post}"),
            Some(json!({"name": " Bendahara "})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["title"], "Bendahara");
    let same = h
        .send(
            Method::PATCH,
            &format!("/api/admin/officials/{official}"),
            Some(json!({"name": "Siti", "nipd": null, "photo_asset_id": null})),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["name"], "Siti");
    assert_eq!(h.audit_count("position", "update").await, position_audits);
    assert_eq!(h.audit_count("official", "update").await, official_audits);
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn reorder_is_audited_on_the_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.positions().await[0]["id"].as_str().unwrap().to_owned();
    let a = h.other_position("A").await;
    let ok = h
        .send(
            Method::PUT,
            "/api/admin/positions/order",
            Some(json!({"ids": [a, head]})),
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
    assert_eq!(entry.object_type, "position");
    assert_eq!(entry.object_id, "order");
    assert_eq!(entry.summary, "Positions reordered");
}

#[sqlx::test]
async fn reactivating_an_active_official_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let official = h.official("Siti").await;
    let (audits, jobs) = (
        h.audit_count("official", "reactivate").await,
        h.purge_jobs().await,
    );
    let again = h.official_action(&official, "reactivate").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["is_active"], true);
    assert_eq!(h.audit_count("official", "reactivate").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);

    let off = h.official_action(&official, "deactivate").await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let (audits, jobs) = (
        h.audit_count("official", "deactivate").await,
        h.purge_jobs().await,
    );
    let again = h.official_action(&official, "deactivate").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["is_active"], false);
    assert_eq!(h.audit_count("official", "deactivate").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn already_inactive_position_deactivates_quietly(pool: PgPool) {
    let h = Harness::new(pool).await;
    let post = h.other_position("Bendahara").await;
    assert_eq!(
        h.position_action(&post, "deactivate").await.status,
        StatusCode::OK
    );
    let (audits, jobs) = (
        h.audit_count("position", "deactivate").await,
        h.purge_jobs().await,
    );
    let again = h.position_action(&post, "deactivate").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["is_active"], false);
    assert_eq!(h.audit_count("position", "deactivate").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn concurrent_official_renames_both_succeed_with_one_final_name(pool: PgPool) {
    let h = Harness::new(pool).await;
    let official = h.official("Siti").await;
    let uri = format!("/api/admin/officials/{official}");
    let rename = |name: &str| {
        h.send(
            Method::PATCH,
            &uri,
            Some(json!({"name": name, "nipd": null, "photo_asset_id": null})),
        )
    };
    let (first, second) = tokio::join!(rename("Siti A"), rename("Siti B"));
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    let name = sqlx::query_scalar!(
        "SELECT name FROM officials WHERE id = $1::text::uuid",
        official
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert!(name == "Siti A" || name == "Siti B", "{name}");
    assert_eq!(h.audit_count("official", "update").await, 2);
}

#[sqlx::test]
async fn government_writes_are_audited_and_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let head = h.positions().await[0]["id"].as_str().unwrap().to_owned();
    let mut purges = h.purge_jobs().await;

    let post = h.other_position("Sekretaris").await;
    purges += 1;
    assert_eq!(h.purge_jobs().await, purges);
    h.head_position(&hamlet).await;
    purges += 1;

    let third = h.positions().await[2]["id"].as_str().unwrap().to_owned();
    for step in 0..4 {
        let reply = match step {
            0 => {
                h.send(
                    Method::PATCH,
                    &format!("/api/admin/positions/{post}"),
                    Some(json!({"name": "Sekdes"})),
                )
                .await
            }
            1 => h.position_action(&post, "deactivate").await,
            2 => h.position_action(&post, "reactivate").await,
            _ => {
                h.send(
                    Method::PUT,
                    "/api/admin/positions/order",
                    Some(json!({"ids": [post, head, third]})),
                )
                .await
            }
        };
        assert!(reply.status.is_success(), "step {step}: {}", reply.body);
        purges += 1;
        assert_eq!(h.purge_jobs().await, purges, "step {step}");
    }
    assert_eq!(h.audit_count("position", "create").await, 2);
    // The rename and the reorder.
    assert_eq!(h.audit_count("position", "update").await, 2);
    assert_eq!(h.audit_count("position", "deactivate").await, 1);
    assert_eq!(h.audit_count("position", "reactivate").await, 1);
    // The audit entry of the rename records the change.
    let changes = sqlx::query_scalar!(
        r#"SELECT changes AS "changes!" FROM audit_entries
           WHERE object_type = 'position' AND action = 'update' AND object_id <> 'order'"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(changes[0]["field"], "name");
    assert_eq!(changes[0]["before"], "Sekretaris");
    assert_eq!(changes[0]["after"], "Sekdes");

    let official = h.official("Siti").await;
    purges += 1;
    for step in 0..3 {
        let reply = match step {
            0 => {
                h.send(
                    Method::PATCH,
                    &format!("/api/admin/officials/{official}"),
                    Some(json!({"name": "Siti A", "nipd": "1", "photo_asset_id": null})),
                )
                .await
            }
            1 => h.official_action(&official, "deactivate").await,
            _ => h.official_action(&official, "reactivate").await,
        };
        assert!(reply.status.is_success(), "step {step}: {}", reply.body);
        purges += 1;
        assert_eq!(h.purge_jobs().await, purges, "step {step}");
    }
    assert_eq!(h.purge_jobs().await, purges);
    for action in ["create", "update", "deactivate", "reactivate"] {
        assert_eq!(h.audit_count("official", action).await, 1, "{action}");
    }
    let changes = sqlx::query_scalar!(
        r#"SELECT changes AS "changes!" FROM audit_entries
           WHERE object_type = 'official' AND action = 'update'"#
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
    assert_eq!(fields, ["name", "nipd"]);

    // Refused writes record nothing and enqueue nothing.
    let refused = h.position_action(&head, "deactivate").await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    let refused = h
        .official_reply(json!({"name": "", "nipd": null, "photo_asset_id": null}))
        .await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(h.purge_jobs().await, purges);
    assert_eq!(h.audit_count("position", "deactivate").await, 1);
}
