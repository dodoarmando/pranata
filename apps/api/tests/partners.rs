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

    async fn list(&self, base: &str) -> Vec<Value> {
        let reply = self.send(Method::GET, base, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body.as_array().unwrap().clone()
    }

    /// An image asset that is ready, with one variant, or one in `status`.
    async fn logo(&self, status: &str) -> Uuid {
        let sha = Uuid::new_v4().as_bytes().repeat(2);
        let user = sqlx::query_scalar!("SELECT id FROM users LIMIT 1")
            .fetch_one(&self.pool)
            .await
            .unwrap();
        let id = sqlx::query_scalar!(
            "INSERT INTO media_assets (sha256, kind, mime, original_name, bytes, status, created_by)
             VALUES ($1, 'image', 'image/png', 'logo.png', 10, $2, $3) RETURNING id",
            sha,
            status,
            user,
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        if status == "ready" {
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

    async fn partner(&self, name: &str) -> Reply {
        let logo = self.logo("ready").await;
        self.send(
            Method::POST,
            PARTNERS,
            Some(json!({"name": name, "logo_asset_id": logo, "url": null})),
        )
        .await
    }

    async fn partner_id(&self, name: &str) -> String {
        let reply = self.partner(name).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn link(&self, label: &str, target: &str) -> Reply {
        self.send(
            Method::POST,
            QUICK_LINKS,
            Some(json!({"label": label, "target": target})),
        )
        .await
    }

    async fn link_id(&self, label: &str) -> String {
        let reply = self.link(label, "/berita").await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn audits(&self, object_type: &str) -> Vec<(String, String, Value)> {
        sqlx::query!(
            r#"SELECT action AS "action!: String", object_id, changes
               FROM audit_entries WHERE object_type = $1 ORDER BY id"#,
            object_type
        )
        .fetch_all(&self.pool)
        .await
        .unwrap()
        .into_iter()
        .map(|row| (row.action, row.object_id, row.changes))
        .collect()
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

const PARTNERS: &str = "/api/admin/partners";
const QUICK_LINKS: &str = "/api/admin/quick-links";

fn anonymous() -> Session {
    Session {
        cookie: String::new(),
        csrf: String::new(),
    }
}

fn ids_of(list: &[Value]) -> Vec<String> {
    list.iter()
        .map(|item| item["id"].as_str().unwrap().to_owned())
        .collect()
}

fn field_codes(reply: &Reply) -> Vec<(String, String)> {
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

#[sqlx::test]
async fn partner_logo_must_be_ready(pool: PgPool) {
    let h = Harness::new(pool).await;
    for status in ["pending", "failed"] {
        let logo = h.logo(status).await;
        let reply = h
            .send(
                Method::POST,
                PARTNERS,
                Some(json!({"name": "BRI", "logo_asset_id": logo, "url": null})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{status}");
        assert_eq!(reply.code(), "logo_not_ready");
    }
    let unknown = h
        .send(
            Method::POST,
            PARTNERS,
            Some(json!({"name": "BRI", "logo_asset_id": Uuid::new_v4(), "url": null})),
        )
        .await;
    assert_eq!(unknown.code(), "logo_not_ready");
    let id = h.partner_id("BRI").await;
    let pending = h.logo("pending").await;
    let reply = h
        .send(
            Method::PATCH,
            &format!("{PARTNERS}/{id}"),
            Some(json!({"name": "BRI", "logo_asset_id": pending, "url": null})),
        )
        .await;
    assert_eq!(reply.code(), "logo_not_ready");
    assert_eq!(h.list(PARTNERS).await.len(), 1);
    assert_eq!(h.audits("partner").await.len(), 1);
}

#[sqlx::test]
async fn partner_url_must_be_https(pool: PgPool) {
    let h = Harness::new(pool).await;
    let logo = h.logo("ready").await;
    let post = |url: Value| {
        h.send(
            Method::POST,
            PARTNERS,
            Some(json!({"name": "BRI", "logo_asset_id": logo, "url": url})),
        )
    };
    for bad in [
        "http://bri.co.id",
        "javascript:alert(1)",
        "bri.co.id",
        "https://",
        &format!("https://bri.co.id/{}", "a".repeat(500)),
    ] {
        let reply = post(json!(bad)).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad}");
        assert_eq!(
            field_codes(&reply),
            [("url".to_owned(), "url_invalid".to_owned())]
        );
    }
    let blank = post(json!("   ")).await;
    assert_eq!(blank.status, StatusCode::CREATED);
    assert!(blank.body["url"].is_null());
    let ok = post(json!(" https://bri.co.id ")).await;
    assert_eq!(ok.status, StatusCode::CREATED, "{}", ok.body);
    assert_eq!(ok.body["url"], "https://bri.co.id");
    assert_eq!(ok.body["logo"]["id"], logo.to_string());
    assert_eq!(ok.body["logo"]["variants"][0]["width"], 480);
    let name = h
        .send(
            Method::POST,
            PARTNERS,
            Some(json!({"name": " ", "logo_asset_id": logo, "url": null})),
        )
        .await;
    assert_eq!(
        field_codes(&name),
        [("name".to_owned(), "name_length".to_owned())]
    );
}

#[sqlx::test]
async fn partners_may_share_a_logo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let logo = h.logo("ready").await;
    for name in ["BRI", "BNI"] {
        let reply = h
            .send(
                Method::POST,
                PARTNERS,
                Some(json!({"name": name, "logo_asset_id": logo, "url": null})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    }
    let list = h.list(PARTNERS).await;
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|p| p["logo"]["id"] == logo.to_string()));
}

#[sqlx::test]
async fn thirty_one_partners_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    for n in 0..30 {
        h.partner_id(&format!("Mitra {n}")).await;
    }
    let reply = h.partner("Satu lagi").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.code(), "validation_failed");
    assert_eq!(reply.body["errors"][0]["code"], "too_many_items");
    assert_eq!(h.list(PARTNERS).await.len(), 30);
}

#[sqlx::test]
async fn seventh_quick_link_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    for n in 0..6 {
        h.link_id(&format!("Tautan {n}")).await;
    }
    let reply = h.link("Ketujuh", "/berita").await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.code(), "validation_failed");
    assert_eq!(
        field_codes(&reply),
        [("label".to_owned(), "too_many_items".to_owned())]
    );
    assert_eq!(h.list(QUICK_LINKS).await.len(), 6);
}

#[sqlx::test]
async fn quick_link_target_must_be_a_site_path(pool: PgPool) {
    let h = Harness::new(pool).await;
    for bad in [
        "https://x.id",
        "//x.id",
        "javascript:alert(1)",
        "berita",
        "",
        "/ berita",
        "/berita\nx",
        &format!("/{}", "a".repeat(200)),
    ] {
        let reply = h.link("Berita", bad).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{bad:?}");
        assert_eq!(
            field_codes(&reply),
            [("target".to_owned(), "link_target_invalid".to_owned())],
            "{bad:?}"
        );
    }
    for good in ["/berita?kategori=umum", "/halaman/sejarah#awal", "/"] {
        let reply = h.link("Berita", good).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{good}: {}", reply.body);
        assert_eq!(reply.body["target"], good);
    }
    let label = h.link("  ", "/berita").await;
    assert_eq!(
        field_codes(&label),
        [("label".to_owned(), "required".to_owned())]
    );
    let long = h.link(&"a".repeat(31), "/berita").await;
    assert_eq!(
        field_codes(&long),
        [("label".to_owned(), "text_too_long".to_owned())]
    );
    let id = h.link_id("Lain").await;
    let reply = h
        .send(
            Method::PATCH,
            &format!("{QUICK_LINKS}/{id}"),
            Some(json!({"label": "Lain", "target": "https://x.id"})),
        )
        .await;
    assert_eq!(reply.code(), "validation_failed");
}

#[test]
fn site_paths() {
    use pranata::quick_links::is_site_path;
    assert!(is_site_path("/"));
    assert!(is_site_path("/berita?kategori=umum"));
    assert!(is_site_path("/halaman/sejarah#awal"));
    assert!(!is_site_path(""));
    assert!(!is_site_path("//x.id"));
    assert!(!is_site_path("/\\x.id"));
    assert!(!is_site_path("berita"));
    assert!(!is_site_path("/a b"));
    assert!(!is_site_path("/a\tb"));
}

async fn ids(h: &Harness, base: &str) -> Vec<String> {
    ids_of(&h.list(base).await)
}

async fn reorder_needs_the_full_list(h: &Harness, base: &str, a: &str, b: &str) {
    let order = format!("{base}/order");
    let put = |ids: Value| h.send(Method::PUT, &order, Some(json!({"ids": ids})));
    for bad in [json!([a]), json!([a, a]), json!([a, b, Uuid::new_v4()])] {
        let reply = put(bad).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "order_mismatch");
    }
    let mut reversed = ids(h, base).await;
    reversed.reverse();
    assert_eq!(put(json!(reversed)).await.status, StatusCode::NO_CONTENT);
    assert_eq!(ids(h, base).await, reversed);
}

#[sqlx::test]
async fn reorder_needs_the_full_list_of_both(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (a, b) = (h.partner_id("A").await, h.partner_id("B").await);
    reorder_needs_the_full_list(&h, PARTNERS, &a, &b).await;
    let (a, b) = (h.link_id("A").await, h.link_id("B").await);
    reorder_needs_the_full_list(&h, QUICK_LINKS, &a, &b).await;
}

#[sqlx::test]
async fn writes_need_content_publish(pool: PgPool) {
    let h = Harness::new(pool).await;
    let partner = h.partner_id("A").await;
    let link = h.link_id("A").await;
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
    let logo = h.logo("ready").await;
    let partner_body = json!({"name": "B", "logo_asset_id": logo, "url": null});
    let link_body = json!({"label": "B", "target": "/berita"});
    let attempts = [
        (
            Method::POST,
            PARTNERS.to_owned(),
            Some(partner_body.clone()),
        ),
        (
            Method::PATCH,
            format!("{PARTNERS}/{partner}"),
            Some(partner_body),
        ),
        (Method::DELETE, format!("{PARTNERS}/{partner}"), None),
        (
            Method::PUT,
            format!("{PARTNERS}/order"),
            Some(json!({"ids": [partner]})),
        ),
        (
            Method::POST,
            QUICK_LINKS.to_owned(),
            Some(link_body.clone()),
        ),
        (
            Method::PATCH,
            format!("{QUICK_LINKS}/{link}"),
            Some(link_body),
        ),
        (Method::DELETE, format!("{QUICK_LINKS}/{link}"), None),
        (
            Method::PUT,
            format!("{QUICK_LINKS}/order"),
            Some(json!({"ids": [link]})),
        ),
    ];
    for base in [PARTNERS, QUICK_LINKS] {
        let reply = h.call(&writer, Method::GET, base, None).await;
        assert_eq!(reply.status, StatusCode::OK);
        let reply = h.call(&staff, Method::GET, base, None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN);
    }
    for (method, uri, body) in attempts {
        let reply = h.call(&writer, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let reply = h.call(&anonymous(), method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
}

#[sqlx::test]
async fn writes_are_audited_and_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (_, jobs) = h.counts("partner").await;
    let logo = h.logo("ready").await;
    let other_logo = h.logo("ready").await;
    let created = h
        .send(
            Method::POST,
            PARTNERS,
            Some(json!({"name": "BRI", "logo_asset_id": logo, "url": null})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let a = created.id();
    let b = h.partner_id("BNI").await;
    assert_eq!(h.counts("partner").await, (2, jobs + 2));
    let path = format!("{PARTNERS}/{a}");
    // The same values, even with padding, change nothing.
    let same = h
        .send(
            Method::PATCH,
            &path,
            Some(json!({"name": " BRI ", "logo_asset_id": logo, "url": " "})),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(h.counts("partner").await, (2, jobs + 2));
    let changed = h
        .send(
            Method::PATCH,
            &path,
            Some(json!({
                "name": "Bank BRI",
                "logo_asset_id": other_logo,
                "url": "https://bri.co.id"
            })),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(changed.body["name"], "Bank BRI");
    assert_eq!(h.counts("partner").await, (3, jobs + 3));
    let entries = h.audits("partner").await;
    let (action, object_id, changes) = &entries[2];
    assert_eq!(
        (action.as_str(), object_id.as_str()),
        ("update", a.as_str())
    );
    let fields: Vec<&str> = changes
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["logo_asset_id", "name", "url"]);
    assert_eq!(entries[0].0, "create");
    let current = ids(&h, PARTNERS).await;
    let order = format!("{PARTNERS}/order");
    let put = |ids: Vec<String>| h.send(Method::PUT, &order, Some(json!({"ids": ids})));
    assert_eq!(put(current.clone()).await.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts("partner").await, (3, jobs + 3));
    let mut reversed = current;
    reversed.reverse();
    assert_eq!(put(reversed).await.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts("partner").await, (4, jobs + 4));
    let entries = h.audits("partner").await;
    assert_eq!(
        (entries[3].0.as_str(), entries[3].1.as_str()),
        ("update", "order")
    );
    let deleted = h
        .send(Method::DELETE, &format!("{PARTNERS}/{b}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts("partner").await, (5, jobs + 5));
    assert_eq!(h.audits("partner").await[4].0, "delete");
    for uri in [format!("{PARTNERS}/{b}"), format!("{PARTNERS}/nope")] {
        let gone = h.send(Method::DELETE, &uri, None).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND);
        assert_eq!(gone.code(), "partner_not_found");
    }
    let missing = h
        .send(
            Method::PATCH,
            &format!("{PARTNERS}/{}", Uuid::new_v4()),
            Some(json!({"name": "X", "logo_asset_id": logo, "url": null})),
        )
        .await;
    assert_eq!(missing.code(), "partner_not_found");
    assert_eq!(h.counts("partner").await, (5, jobs + 5));
}

#[sqlx::test]
async fn quick_link_writes_are_audited_and_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (_, jobs) = h.counts("quick_link").await;
    let a = h.link_id("Berita").await;
    let b = h.link_id("Agenda").await;
    assert_eq!(h.counts("quick_link").await, (2, jobs + 2));
    let path = format!("{QUICK_LINKS}/{a}");
    let same = h
        .send(
            Method::PATCH,
            &path,
            Some(json!({"label": " Berita ", "target": "/berita"})),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(h.counts("quick_link").await, (2, jobs + 2));
    let changed = h
        .send(
            Method::PATCH,
            &path,
            Some(json!({"label": "Kabar", "target": "/berita?kategori=umum"})),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(changed.body["label"], "Kabar");
    assert_eq!(h.counts("quick_link").await, (3, jobs + 3));
    let entries = h.audits("quick_link").await;
    let fields: Vec<&str> = entries[2]
        .2
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["label", "target"]);
    let current = ids(&h, QUICK_LINKS).await;
    let order = format!("{QUICK_LINKS}/order");
    let put = |ids: Vec<String>| h.send(Method::PUT, &order, Some(json!({"ids": ids})));
    assert_eq!(put(current.clone()).await.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts("quick_link").await, (3, jobs + 3));
    let mut reversed = current;
    reversed.reverse();
    assert_eq!(put(reversed).await.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts("quick_link").await, (4, jobs + 4));
    assert_eq!(
        (
            h.audits("quick_link").await[3].0.as_str(),
            h.audits("quick_link").await[3].1.as_str()
        ),
        ("update", "order")
    );
    let deleted = h
        .send(Method::DELETE, &format!("{QUICK_LINKS}/{b}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(h.counts("quick_link").await, (5, jobs + 5));
    for uri in [format!("{QUICK_LINKS}/{b}"), format!("{QUICK_LINKS}/nope")] {
        let gone = h.send(Method::DELETE, &uri, None).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND);
        assert_eq!(gone.code(), "quick_link_not_found");
    }
    assert_eq!(h.counts("quick_link").await, (5, jobs + 5));
}

#[sqlx::test]
async fn public_lists_are_ordered(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.partner_id("Pertama").await;
    h.partner_id("Kedua").await;
    h.link_id("Satu").await;
    h.link_id("Dua").await;
    let mut partners = ids(&h, PARTNERS).await;
    partners.reverse();
    h.send(
        Method::PUT,
        &format!("{PARTNERS}/order"),
        Some(json!({"ids": partners})),
    )
    .await;
    let mut links = ids(&h, QUICK_LINKS).await;
    links.reverse();
    h.send(
        Method::PUT,
        &format!("{QUICK_LINKS}/order"),
        Some(json!({"ids": links})),
    )
    .await;
    let reply = h
        .call(&anonymous(), Method::GET, "/api/public/partners", None)
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let names: Vec<&str> = reply
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Kedua", "Pertama"]);
    assert!(reply.body[0].get("id").is_none());
    assert!(reply.body[0]["logo"]["variants"][0]["url"].is_string());
    let reply = h
        .call(&anonymous(), Method::GET, "/api/public/quick-links", None)
        .await;
    assert_eq!(reply.status, StatusCode::OK);
    let labels: Vec<&str> = reply
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["Dua", "Satu"]);
    assert_eq!(reply.body[0]["target"], "/berita");
    assert!(reply.body[0].get("id").is_none());
}

#[sqlx::test]
async fn public_lists_are_404_before_setup(pool: PgPool) {
    let app = pranata::app(test_state(pool));
    for uri in ["/api/public/partners", "/api/public/quick-links"] {
        let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["code"], "village_not_initialized");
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
