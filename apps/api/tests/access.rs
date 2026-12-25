mod common;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
    response::Response,
};
use common::{administrator_role, test_state_with_clock};
use http_body_util::BodyExt;
use pranata::{
    access::Permission,
    auth,
    ids::{RoleId, UserId},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";

struct Reply {
    status: StatusCode,
    body: Value,
}

/// The reply and the cookie it sets, as `name=value`.
async fn reply_of(response: Response) -> (Reply, Option<String>) {
    let (parts, body) = response.into_parts();
    let cookie = parts.headers.get(header::SET_COOKIE).map(|value| {
        value
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned()
    });
    let bytes = body.collect().await.unwrap().to_bytes();
    let reply = Reply {
        status: parts.status,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    };
    (reply, cookie)
}

struct Harness {
    pool: PgPool,
    app: Router,
    clock: std::sync::Arc<common::FixedClock>,
}

impl Harness {
    fn new(pool: PgPool) -> Self {
        let clock = common::FixedClock::new();
        let app = pranata::app(test_state_with_clock(pool.clone(), clock.clone()));
        Self { pool, app, clock }
    }

    async fn role(&self, name: &str, permissions: &[&str]) -> RoleId {
        let id = sqlx::query_scalar!(
            r#"INSERT INTO roles (name) VALUES ($1) RETURNING id AS "id: RoleId""#,
            name
        )
        .fetch_one(&self.pool)
        .await
        .unwrap();
        for permission in permissions {
            sqlx::query!(
                "INSERT INTO role_permissions (role_id, permission) VALUES ($1, $2)",
                id.0,
                permission
            )
            .execute(&self.pool)
            .await
            .unwrap();
        }
        id
    }

    async fn user(&self, username: &str, role: RoleId) -> UserId {
        let hash = auth::password::hash_password(PASSWORD).unwrap();
        sqlx::query_scalar!(
            r#"INSERT INTO users (username, display_name, password_hash, role_id)
               VALUES ($1, 'Budi Santoso', $2, $3) RETURNING id AS "id: UserId""#,
            username,
            hash,
            role.0
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn send(&self, request: Request<Body>) -> (Reply, Option<String>) {
        reply_of(self.app.clone().oneshot(request).await.unwrap()).await
    }

    /// Sign in and return the cookie and CSRF token.
    async fn login(&self, username: &str) -> (String, String) {
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": username, "password": PASSWORD}).to_string(),
            ))
            .unwrap();
        let (reply, cookie) = self.send(request).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        (
            cookie.unwrap(),
            reply.body["csrf_token"].as_str().unwrap().to_owned(),
        )
    }

    async fn me(&self, cookie: &str) -> Reply {
        let request = Request::builder()
            .uri("/api/auth/me")
            .header(header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap();
        self.send(request).await.0
    }
}

#[sqlx::test]
async fn catalogue_matches_the_database_check(pool: PgPool) {
    let h = Harness::new(pool);
    let all: Vec<&str> = Permission::ALL.iter().map(|p| p.as_str()).collect();
    h.role("Semua", &all).await;

    let role = h.role("Lain", &[]).await;
    let rejected = sqlx::query!(
        "INSERT INTO role_permissions (role_id, permission) VALUES ($1, 'resident.read')",
        role.0
    )
    .execute(&h.pool)
    .await;
    assert!(rejected.is_err());

    for permission in Permission::ALL {
        assert_eq!(permission.as_str().parse::<Permission>(), Ok(permission));
        assert_eq!(
            serde_json::to_value(permission).unwrap(),
            json!(permission.as_str())
        );
    }
    assert!("resident.read".parse::<Permission>().is_err());
}

#[sqlx::test]
async fn administrators_hold_every_permission(pool: PgPool) {
    let h = Harness::new(pool);
    let role = administrator_role(&h.pool).await;
    let created = auth::create_user_with_access_link(
        &h.pool,
        "siti",
        "Siti",
        role,
        None,
        h.clock.now_for_test(),
    )
    .await
    .unwrap();
    let redeem = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/access-links/redeem")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"token": created.access_link_token, "password": PASSWORD}).to_string(),
        ))
        .unwrap();
    assert_eq!(h.send(redeem).await.0.status, StatusCode::NO_CONTENT);

    let (cookie, _) = h.login("siti").await;
    let me = h.me(&cookie).await;
    let expected: Vec<&str> = Permission::ALL.iter().map(|p| p.as_str()).collect();
    assert_eq!(me.body["user"]["permissions"], json!(expected));
}

#[sqlx::test]
async fn a_role_with_an_unknown_permission_still_signs_in(pool: PgPool) {
    let h = Harness::new(pool);
    let role = h.role("Petugas", &["content.write"]).await;
    h.user("budi", role).await;
    common::grant_unknown(&h.pool, role).await;

    let (cookie, _) = h.login("budi").await;
    let me = h.me(&cookie).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.body);
    assert_eq!(me.body["user"]["permissions"], json!(["content.write"]));
}

#[sqlx::test]
async fn users_need_a_role(pool: PgPool) {
    let rejected =
        sqlx::query!("INSERT INTO users (username, display_name) VALUES ('baru', 'Baru')")
            .execute(&pool)
            .await;
    assert!(rejected.is_err());
}

#[sqlx::test]
async fn administrator_role_is_unique(pool: PgPool) {
    let rejected =
        sqlx::query!("INSERT INTO roles (name, is_administrator) VALUES ('Kedua', true)")
            .execute(&pool)
            .await;
    assert!(rejected.is_err());
}

#[sqlx::test]
async fn role_names_are_unique_ignoring_case(pool: PgPool) {
    let rejected = sqlx::query!("INSERT INTO roles (name) VALUES ('administrator')")
        .execute(&pool)
        .await;
    assert!(rejected.is_err());
}

#[sqlx::test]
async fn role_without_village_manage_cannot_edit_profile(pool: PgPool) {
    let h = Harness::new(pool);
    let role = h.role("Penulis", &["content.write"]).await;
    h.user("budi", role).await;
    let (cookie, csrf) = h.login("budi").await;

    let put = Request::builder()
        .method(Method::PUT)
        .uri("/api/admin/village/profile")
        .header(header::COOKIE, &cookie)
        .header("x-csrf-token", &csrf)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"overview": null, "vision": null, "missions": [], "rpjmdes": null, "updated_at": "2026-11-24T08:00:00Z"})
                .to_string(),
        ))
        .unwrap();
    let (denied, _) = h.send(put).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(denied.body["code"], "permission_denied");

    let get = Request::builder()
        .uri("/api/admin/village/profile")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    assert_eq!(h.send(get).await.0.status, StatusCode::FORBIDDEN);

    // `content.write` is enough for the media routes: they answer something else.
    let boundary = "pranata-test-boundary";
    let upload = Request::builder()
        .method(Method::POST)
        .uri("/api/admin/media")
        .header(header::COOKIE, &cookie)
        .header("x-csrf-token", &csrf)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(format!("--{boundary}--\r\n")))
        .unwrap();
    assert_ne!(h.send(upload).await.0.status, StatusCode::FORBIDDEN);
    let read = Request::builder()
        .uri(format!("/api/admin/media/{}", uuid::Uuid::new_v4()))
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    assert_eq!(h.send(read).await.0.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn role_without_any_media_permission_cannot_upload(pool: PgPool) {
    let h = Harness::new(pool);
    let role = h.role("Pengawas", &["audit.read"]).await;
    h.user("budi", role).await;
    let (cookie, csrf) = h.login("budi").await;

    let boundary = "pranata-test-boundary";
    let upload = Request::builder()
        .method(Method::POST)
        .uri("/api/admin/media")
        .header(header::COOKIE, &cookie)
        .header("x-csrf-token", &csrf)
        .header(
            header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(Body::from(format!("--{boundary}--\r\n")))
        .unwrap();
    let (denied, _) = h.send(upload).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(denied.body["code"], "permission_denied");
    let read = Request::builder()
        .uri(format!("/api/admin/media/{}", uuid::Uuid::new_v4()))
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    assert_eq!(h.send(read).await.0.status, StatusCode::FORBIDDEN);
    // The Permission is checked before the id is parsed.
    let malformed = Request::builder()
        .uri("/api/admin/media/not-a-uuid")
        .header(header::COOKIE, &cookie)
        .body(Body::empty())
        .unwrap();
    let (denied, _) = h.send(malformed).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(denied.body["code"], "permission_denied");
}

#[sqlx::test]
async fn me_lists_role_and_permissions(pool: PgPool) {
    let h = Harness::new(pool);
    let role = administrator_role(&h.pool).await;
    h.user("budi", role).await;
    let (cookie, _) = h.login("budi").await;

    let me = h.me(&cookie).await;
    assert_eq!(me.body["user"]["role"]["name"], "Administrator");
    assert_eq!(me.body["user"]["role"]["is_administrator"], true);
    assert_eq!(me.body["user"]["role"]["id"], json!(role.0));
}

#[sqlx::test]
async fn permissions_follow_the_catalogue_order_and_edits_apply_at_once(pool: PgPool) {
    let h = Harness::new(pool);
    let role = h
        .role("Editor", &["content.publish", "content.write"])
        .await;
    h.user("budi", role).await;
    let (cookie, _) = h.login("budi").await;

    let me = h.me(&cookie).await;
    assert_eq!(
        me.body["user"]["permissions"],
        json!(["content.write", "content.publish"])
    );
    assert_eq!(me.body["user"]["role"]["is_administrator"], false);

    sqlx::query!("DELETE FROM role_permissions WHERE role_id = $1", role.0)
        .execute(&h.pool)
        .await
        .unwrap();
    let me = h.me(&cookie).await;
    assert_eq!(me.body["user"]["permissions"], json!([]));
}

#[sqlx::test]
async fn permission_is_checked_before_the_request_body(pool: PgPool) {
    let h = Harness::new(pool);
    let writer = h.role("Penulis", &["content.write"]).await;
    h.user("budi", writer).await;
    let (cookie, csrf) = h.login("budi").await;

    let put = |content_type: &str, body: String| {
        Request::builder()
            .method(Method::PUT)
            .uri("/api/admin/village/profile")
            .header(header::COOKIE, &cookie)
            .header("x-csrf-token", &csrf)
            .header(header::CONTENT_TYPE, content_type.to_owned())
            .body(Body::from(body))
            .unwrap()
    };
    for request in [
        put("application/json", "{not json".to_owned()),
        put("application/json", json!({"overview": null}).to_string()),
        put("text/plain", "overview".to_owned()),
    ] {
        let (denied, _) = h.send(request).await;
        assert_eq!(denied.status, StatusCode::FORBIDDEN);
        assert_eq!(denied.body["code"], "permission_denied");
    }

    let watcher = h.role("Pengawas", &["audit.read"]).await;
    h.user("siti", watcher).await;
    let (cookie, csrf) = h.login("siti").await;
    let upload = Request::builder()
        .method(Method::POST)
        .uri("/api/admin/media")
        .header(header::COOKIE, &cookie)
        .header("x-csrf-token", &csrf)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from("{}"))
        .unwrap();
    let (denied, _) = h.send(upload).await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);
    assert_eq!(denied.body["code"], "permission_denied");
}

/// A POST with a JSON body, signed in when `session` (cookie and CSRF token)
/// is given.
fn post(uri: &str, session: Option<&(String, String)>, body: &Value) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some((cookie, csrf)) = session {
        builder = builder
            .header(header::COOKIE, cookie)
            .header("x-csrf-token", csrf);
    }
    builder.body(Body::from(body.to_string())).unwrap()
}

/// Send `first` and then `second` while `user`'s row is locked. Each one is
/// waiting for the lock before the test goes on, and PostgreSQL hands the row
/// over in the order they queued, so `first` commits first.
async fn queue_behind_user_lock(
    h: &Harness,
    user: UserId,
    first: Request<Body>,
    second: Request<Body>,
) -> (Reply, Reply) {
    let holder = common::lock_user(&h.pool, user).await;
    let spawn = |request: Request<Body>| {
        let app = h.app.clone();
        tokio::spawn(async move { reply_of(app.oneshot(request).await.unwrap()).await.0 })
    };
    let first = spawn(first);
    common::wait_for_lock_waits(&h.pool, 1).await;
    let second = spawn(second);
    common::wait_for_lock_waits(&h.pool, 2).await;
    holder.commit().await.unwrap();
    (first.await.unwrap(), second.await.unwrap())
}

async fn link_token(h: &Harness, user: UserId) -> String {
    let mut conn = h.pool.acquire().await.unwrap();
    auth::access_link::create(&mut conn, user, None, h.clock.now_for_test())
        .await
        .unwrap()
}

fn redeem_request(token: &str) -> Request<Body> {
    post(
        "/api/auth/access-links/redeem",
        None,
        &json!({"token": token, "password": "a brand new password"}),
    )
}

#[sqlx::test]
async fn redeem_races_deactivation(pool: PgPool) {
    let h = Harness::new(pool);
    let admin_role = administrator_role(&h.pool).await;
    h.user("admin", admin_role).await;
    let admin = h.login("admin").await;
    let writer = h.role("Penulis", &["content.write"]).await;

    // The redemption queues first: both succeed, and the deactivation wins
    // in the end.
    let budi = h.user("budi", writer).await;
    let token = link_token(&h, budi).await;
    let (redeemed, deactivated) = queue_behind_user_lock(
        &h,
        budi,
        redeem_request(&token),
        post(
            &format!("/api/admin/users/{}/deactivate", budi.0),
            Some(&admin),
            &json!({}),
        ),
    )
    .await;
    assert_eq!(redeemed.status, StatusCode::NO_CONTENT, "{}", redeemed.body);
    assert_eq!(deactivated.status, StatusCode::OK, "{}", deactivated.body);
    assert_eq!(deactivated.body["is_active"], false);

    // The deactivation queues first: the link is revoked.
    let siti = h.user("siti", writer).await;
    let token = link_token(&h, siti).await;
    let (deactivated, redeemed) = queue_behind_user_lock(
        &h,
        siti,
        post(
            &format!("/api/admin/users/{}/deactivate", siti.0),
            Some(&admin),
            &json!({}),
        ),
        redeem_request(&token),
    )
    .await;
    assert_eq!(deactivated.status, StatusCode::OK, "{}", deactivated.body);
    assert_eq!(redeemed.status, StatusCode::GONE, "{}", redeemed.body);
    assert_eq!(redeemed.body["code"], "access_link_revoked");
    let used = sqlx::query_scalar!(
        r#"SELECT used_at IS NOT NULL AS "used!" FROM access_links WHERE user_id = $1"#,
        siti.0
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert!(!used);
}

#[sqlx::test]
async fn issue_link_races_deactivation(pool: PgPool) {
    let h = Harness::new(pool);
    let admin_role = administrator_role(&h.pool).await;
    h.user("admin", admin_role).await;
    let admin = h.login("admin").await;
    let writer = h.role("Penulis", &["content.write"]).await;
    let issue = |user: UserId| {
        post(
            &format!("/api/admin/users/{}/access-links", user.0),
            Some(&admin),
            &json!({}),
        )
    };
    let deactivate = |user: UserId| {
        post(
            &format!("/api/admin/users/{}/deactivate", user.0),
            Some(&admin),
            &json!({}),
        )
    };

    // The link is issued first: the deactivation revokes it.
    let budi = h.user("budi", writer).await;
    let (issued, deactivated) =
        queue_behind_user_lock(&h, budi, issue(budi), deactivate(budi)).await;
    assert_eq!(issued.status, StatusCode::CREATED, "{}", issued.body);
    assert_eq!(deactivated.status, StatusCode::OK, "{}", deactivated.body);
    let token = issued.body["url"]
        .as_str()
        .unwrap()
        .split_once('#')
        .unwrap()
        .1;
    let (redeemed, _) = h.send(redeem_request(token)).await;
    assert_eq!(redeemed.status, StatusCode::GONE, "{}", redeemed.body);
    assert_eq!(redeemed.body["code"], "access_link_revoked");

    // The deactivation queues first: no link is issued.
    let siti = h.user("siti", writer).await;
    let (deactivated, issued) =
        queue_behind_user_lock(&h, siti, deactivate(siti), issue(siti)).await;
    assert_eq!(deactivated.status, StatusCode::OK, "{}", deactivated.body);
    assert_eq!(issued.status, StatusCode::CONFLICT, "{}", issued.body);
    assert_eq!(issued.body["code"], "user_inactive");
    let links = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM access_links WHERE user_id = $1"#,
        siti.0
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(links, 0);
}
