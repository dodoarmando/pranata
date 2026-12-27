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

    async fn tree(&self) -> Value {
        let reply = self.send(Method::GET, "/api/admin/region", None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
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

    async fn child_reply(&self, parent: &str, number: i64) -> Reply {
        self.send(
            Method::POST,
            &format!("/api/admin/region/units/{parent}/children"),
            Some(json!({"number": number})),
        )
        .await
    }

    async fn child(&self, parent: &str, number: i64) -> String {
        let reply = self.child_reply(parent, number).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn patch(&self, id: &str, body: Value) -> Reply {
        self.send(
            Method::PATCH,
            &format!("/api/admin/region/units/{id}"),
            Some(body),
        )
        .await
    }

    async fn action(&self, method: Method, id: &str, action: &str) -> Reply {
        let uri = if action.is_empty() {
            format!("/api/admin/region/units/{id}")
        } else {
            format!("/api/admin/region/units/{id}/{action}")
        };
        self.send(method, &uri, None).await
    }

    async fn set_has_rw(&self, has_rw: bool) -> Reply {
        let settings = self
            .send(Method::GET, "/api/admin/village/settings", None)
            .await
            .body;
        let mut body = json!({
            "hamlet_term": settings["hamlet_term"],
            "region_has_rw": has_rw,
            "logo_asset_id": null,
            "primary_colour": null,
            "office": {"address": null, "postal_code": null, "phone": null, "email": null, "whatsapp": null},
            "office_hours": [],
            "social_links": [],
            "tile_source": "openstreetmap",
            "service_url": null,
            "updated_at": settings["updated_at"],
        });
        body["region_has_rw"] = json!(has_rw);
        self.send(Method::PUT, "/api/admin/village/settings", Some(body))
            .await
    }

    async fn audit_count(&self, action: &str) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries
               WHERE object_type = 'region_unit' AND action = $1"#,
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

#[sqlx::test]
async fn builds_a_three_level_tree(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("  I Cikadu ").await;
    let rw = h.child(&hamlet, 1).await;
    let rt1 = h.child(&rw, 1).await;
    let rt2 = h.child(&rw, 2).await;

    let tree = h.tree().await;
    assert_eq!(tree["hamlet_term"], "Dusun");
    assert_eq!(tree["has_rw"], true);
    assert_eq!(
        tree["hamlets"],
        json!([{
            "id": hamlet,
            "name": "I Cikadu",
            "is_active": true,
            "head": null,
            "rws": [{
                "id": rw,
                "number": 1,
                "is_active": true,
                "rts": [
                    {"id": rt1, "number": 1, "is_active": true},
                    {"id": rt2, "number": 2, "is_active": true},
                ],
            }],
            "rts": [],
        }])
    );
    assert_eq!(h.audit_count("create").await, 4);
}

#[sqlx::test]
async fn child_replies_name_the_level(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let rw = h.child_reply(&hamlet, 3).await;
    assert_eq!(rw.body["level"], "rw");
    assert_eq!(rw.body["number"], 3);
    let rt = h.child_reply(&rw.id(), 1).await;
    assert_eq!(rt.body["level"], "rt");
}

#[sqlx::test]
async fn without_rw_level_rts_hang_under_hamlets(pool: PgPool) {
    let h = Harness::new(pool).await;
    let set = h.set_has_rw(false).await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.body);
    let hamlet = h.hamlet("A").await;
    let child = h.child_reply(&hamlet, 2).await;
    assert_eq!(child.status, StatusCode::CREATED, "{}", child.body);
    assert_eq!(child.body["level"], "rt");
    let tree = h.tree().await;
    assert_eq!(tree["has_rw"], false);
    assert_eq!(tree["hamlets"][0]["rws"], json!([]));
    assert_eq!(
        tree["hamlets"][0]["rts"],
        json!([{"id": child.id(), "number": 2, "is_active": true}])
    );
}

#[sqlx::test]
async fn rw_numbers_are_unique_across_the_village(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (a, b) = (h.hamlet("A").await, h.hamlet("B").await);
    let rw_a = h.child(&a, 1).await;
    let taken = h.child_reply(&b, 1).await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.code(), "region_number_taken");
    let rw_b = h.child(&b, 2).await;
    // RT numbers repeat across RWs but not within one.
    h.child(&rw_a, 1).await;
    h.child(&rw_b, 1).await;
    assert_eq!(h.child_reply(&rw_b, 1).await.code(), "region_number_taken");
}

#[sqlx::test]
async fn numbers_and_names_are_validated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    for number in [0, 1000, -1, 70000] {
        let reply = h.child_reply(&hamlet, number).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{number}");
        assert_eq!(
            reply.body["errors"],
            json!([{"field": "number", "code": "number_invalid"}])
        );
    }
    h.child(&hamlet, 999).await;
    for name in ["", "   ", &"x".repeat(61)] {
        let reply = h
            .send(
                Method::POST,
                "/api/admin/region/hamlets",
                Some(json!({"name": name})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.body["errors"],
            json!([{"field": "name", "code": "name_length"}])
        );
    }
    h.hamlet(&"x".repeat(60)).await;
    let duplicate = h
        .send(
            Method::POST,
            "/api/admin/region/hamlets",
            Some(json!({"name": " a "})),
        )
        .await;
    assert_eq!(duplicate.status, StatusCode::CONFLICT);
    assert_eq!(duplicate.code(), "region_name_taken");
}

#[sqlx::test]
async fn rt_cannot_have_children(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let rw = h.child(&hamlet, 1).await;
    let rt = h.child(&rw, 1).await;
    let reply = h.child_reply(&rt, 1).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.body["errors"],
        json!([{"field": "parent_id", "code": "region_parent_invalid"}])
    );
    let unknown = h.child_reply(&Uuid::new_v4().to_string(), 1).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.code(), "region_unit_not_found");
    let malformed = h.child_reply("nope", 1).await;
    assert_eq!(malformed.status, StatusCode::NOT_FOUND);
    assert_eq!(malformed.code(), "region_unit_not_found");
}

#[sqlx::test]
async fn units_are_edited_by_their_own_field(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (a, b) = (h.hamlet("A").await, h.hamlet("B").await);
    let rw = h.child(&a, 1).await;

    let renamed = h.patch(&a, json!({"name": "  Cikadu "})).await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(renamed.body["name"], "Cikadu");
    assert_eq!(
        h.patch(&a, json!({"name": "b"})).await.code(),
        "region_name_taken"
    );
    let renumbered = h.patch(&rw, json!({"number": 7})).await;
    assert_eq!(renumbered.body["number"], 7);
    assert_eq!(renumbered.body["level"], "rw");
    h.child(&b, 1).await;
    assert_eq!(
        h.patch(&rw, json!({"number": 1})).await.code(),
        "region_number_taken"
    );

    for (id, body, field) in [
        (&a, json!({"number": 3}), "name"),
        (&a, json!({}), "name"),
        (&rw, json!({"name": "X"}), "number"),
        (&rw, json!({}), "number"),
    ] {
        let reply = h.patch(id, body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.body["errors"],
            json!([{"field": field, "code": "invalid"}])
        );
    }
    let missing = h
        .patch(&Uuid::new_v4().to_string(), json!({"name": "X"}))
        .await;
    assert_eq!(missing.code(), "region_unit_not_found");
    assert_eq!(h.audit_count("update").await, 2);
}

#[sqlx::test]
async fn deactivation_needs_inactive_children(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let rw = h.child(&hamlet, 1).await;
    let blocked = h.action(Method::POST, &hamlet, "deactivate").await;
    assert_eq!(blocked.status, StatusCode::CONFLICT);
    assert_eq!(blocked.code(), "region_unit_has_active_children");
    let rw_off = h.action(Method::POST, &rw, "deactivate").await;
    assert_eq!(rw_off.status, StatusCode::OK, "{}", rw_off.body);
    assert_eq!(rw_off.body["is_active"], false);
    let off = h.action(Method::POST, &hamlet, "deactivate").await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    assert_eq!(h.tree().await["hamlets"][0]["is_active"], false);
    assert_eq!(h.audit_count("deactivate").await, 2);
}

#[sqlx::test]
async fn reactivation_needs_an_active_parent(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let rw = h.child(&hamlet, 1).await;
    h.action(Method::POST, &rw, "deactivate").await;
    h.action(Method::POST, &hamlet, "deactivate").await;

    let blocked = h.action(Method::POST, &rw, "reactivate").await;
    assert_eq!(blocked.status, StatusCode::CONFLICT);
    assert_eq!(blocked.code(), "region_parent_inactive");
    let child = h.child_reply(&hamlet, 2).await;
    assert_eq!(child.status, StatusCode::CONFLICT);
    assert_eq!(child.code(), "region_parent_inactive");

    assert_eq!(
        h.action(Method::POST, &hamlet, "reactivate").await.status,
        StatusCode::OK
    );
    let back = h.action(Method::POST, &rw, "reactivate").await;
    assert_eq!(back.status, StatusCode::OK, "{}", back.body);
    assert_eq!(back.body["is_active"], true);
    assert_eq!(h.audit_count("reactivate").await, 2);
}

#[sqlx::test]
async fn used_units_cannot_be_deleted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let rw = h.child(&hamlet, 1).await;
    let rt = h.child(&rw, 1).await;
    // Inactive children still count: the unit is in use.
    h.action(Method::POST, &rt, "deactivate").await;
    let in_use = h.action(Method::DELETE, &rw, "").await;
    assert_eq!(in_use.status, StatusCode::CONFLICT);
    assert_eq!(in_use.code(), "region_unit_in_use");

    let deleted = h.action(Method::DELETE, &rt, "").await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT);
    assert_eq!(h.audit_count("delete").await, 1);
    assert_eq!(h.tree().await["hamlets"][0]["rws"][0]["rts"], json!([]));
    assert_eq!(
        h.action(Method::DELETE, &rt, "").await.code(),
        "region_unit_not_found"
    );
    assert_eq!(
        h.action(Method::DELETE, &rw, "").await.status,
        StatusCode::NO_CONTENT
    );
}

/// A Family at `rt` with one member in `state`. Runtime SQL: this file tests
/// the region tree, not how a Family is saved.
async fn family_at(pool: &PgPool, rt: &str, state: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO families (id, rt_id) VALUES ($1, $2)")
        .bind(id)
        .bind(rt.parse::<Uuid>().unwrap())
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO residents (family_id, position, state, name, sex, relationship)
         VALUES ($1, 1, $2, 'Kartini', 'female', 'head')",
    )
    .bind(id)
    .bind(state)
    .execute(pool)
    .await
    .unwrap();
    id
}

#[sqlx::test]
async fn an_rt_that_families_live_in_is_kept(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("Makmur").await;
    let rw = h.child(&hamlet, 1).await;
    let rt = h.child(&rw, 1).await;
    family_at(&h.pool, &rt, "active").await;

    let refused = h.action(Method::POST, &rt, "deactivate").await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.body);
    assert_eq!(refused.code(), "region_unit_has_families");
    let refused = h.action(Method::DELETE, &rt, "").await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.body);
    assert_eq!(refused.code(), "region_unit_in_use");

    // Once nobody lives there it can be closed, but its record stays.
    let empty = h.child(&rw, 2).await;
    family_at(&h.pool, &empty, "left").await;
    let closed = h.action(Method::POST, &empty, "deactivate").await;
    assert_eq!(closed.status, StatusCode::OK, "{}", closed.body);
    let refused = h.action(Method::DELETE, &empty, "").await;
    assert_eq!(refused.code(), "region_unit_in_use");
}

/// After the lock the changes keep where a Family was.
#[sqlx::test]
async fn an_rt_that_a_family_moved_away_from_is_kept(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("Makmur").await;
    let rw = h.child(&hamlet, 1).await;
    let [left, passed, now] = [
        h.child(&rw, 1).await,
        h.child(&rw, 2).await,
        h.child(&rw, 3).await,
    ];
    let family = family_at(&h.pool, &now, "active").await;
    for (before, after) in [(&left, &passed), (&passed, &now)] {
        sqlx::query(
            "WITH moved AS (
                 INSERT INTO population_changes
                     (id, kind, happened_on, record_correction, digest, recorded_at, recorded_by)
                 SELECT gen_random_uuid(), 'move', '2026-11-20', false, '', now(), id
                 FROM users LIMIT 1 RETURNING id)
             INSERT INTO population_change_families
                 (change_id, family_id, rt_before, rt_after, address_written, created)
             SELECT id, $1, $2, $3, false, false FROM moved",
        )
        .bind(family)
        .bind(before.parse::<Uuid>().unwrap())
        .bind(after.parse::<Uuid>().unwrap())
        .execute(&h.pool)
        .await
        .unwrap();
    }
    for rt in [&left, &passed] {
        let refused = h.action(Method::DELETE, rt, "").await;
        assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.body);
        assert_eq!(refused.code(), "region_unit_in_use");
        let closed = h.action(Method::POST, rt, "deactivate").await;
        assert_eq!(closed.status, StatusCode::OK, "{}", closed.body);
    }
}

/// A Family being saved holds its RT, so the deactivation waits and then
/// sees it.
#[sqlx::test]
async fn deactivating_an_rt_waits_for_a_family_being_saved(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("Makmur").await;
    let rw = h.child(&hamlet, 1).await;
    let rt = h.child(&rw, 1).await;
    let mut saving = h.pool.begin().await.unwrap();
    let family = Uuid::new_v4();
    let rt_id: Uuid = rt.parse().unwrap();
    sqlx::query("SELECT id FROM region_units WHERE id = $1 FOR SHARE")
        .bind(rt_id)
        .execute(&mut *saving)
        .await
        .unwrap();
    let (refused, ()) = tokio::join!(h.action(Method::POST, &rt, "deactivate"), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        sqlx::query("INSERT INTO families (id, rt_id) VALUES ($1, $2)")
            .bind(family)
            .bind(rt_id)
            .execute(&mut *saving)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO residents (family_id, position, name, sex, relationship)
             VALUES ($1, 1, 'Kartini', 'female', 'head')",
        )
        .bind(family)
        .execute(&mut *saving)
        .await
        .unwrap();
        saving.commit().await.unwrap();
    });
    assert_eq!(
        refused.code(),
        "region_unit_has_families",
        "{}",
        refused.body
    );
}

#[sqlx::test]
async fn rw_level_cannot_change_once_used(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    h.child(&hamlet, 1).await;
    let before = h.tree().await;
    let refused = h.set_has_rw(false).await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.body);
    assert_eq!(refused.code(), "region_levels_in_use");
    assert_eq!(h.tree().await, before);
    // Staying as it is remains allowed.
    assert_eq!(h.set_has_rw(true).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn rw_level_can_change_while_only_hamlets_exist(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.hamlet("A").await;
    assert_eq!(h.set_has_rw(false).await.status, StatusCode::OK);
}

#[sqlx::test]
async fn reorder_needs_the_full_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let ids = [
        h.hamlet("A").await,
        h.hamlet("B").await,
        h.hamlet("C").await,
    ];
    let names = |tree: &Value| -> Vec<String> {
        tree["hamlets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|hamlet| hamlet["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&h.tree().await), ["A", "B", "C"]);

    for bad in [
        json!({"ids": [ids[0], ids[1]]}),
        json!({"ids": [ids[0], ids[1], ids[1]]}),
        json!({"ids": [ids[0], ids[1], Uuid::new_v4()]}),
    ] {
        let reply = h
            .send(Method::PUT, "/api/admin/region/hamlets/order", Some(bad))
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(reply.code(), "order_mismatch");
    }
    assert_eq!(names(&h.tree().await), ["A", "B", "C"]);

    let reversed: Vec<&String> = ids.iter().rev().collect();
    let ok = h
        .send(
            Method::PUT,
            "/api/admin/region/hamlets/order",
            Some(json!({"ids": reversed})),
        )
        .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
    assert_eq!(names(&h.tree().await), ["C", "B", "A"]);
    // A Hamlet added later goes last.
    h.hamlet("D").await;
    assert_eq!(names(&h.tree().await), ["C", "B", "A", "D"]);
}

#[sqlx::test]
async fn unchanged_unit_patch_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let rw = h.child(&hamlet, 3).await;
    let (audits, jobs) = (h.audit_count("update").await, h.purge_jobs().await);
    let same = h.patch(&hamlet, json!({"name": " A "})).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["name"], "A");
    let same = h.patch(&rw, json!({"number": 3})).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["number"], 3);
    assert_eq!(h.audit_count("update").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn reorder_is_audited_on_the_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (a, b) = (h.hamlet("A").await, h.hamlet("B").await);
    let ok = h
        .send(
            Method::PUT,
            "/api/admin/region/hamlets/order",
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
    assert_eq!(entry.object_type, "region_unit");
    assert_eq!(entry.object_id, "order");
    assert_eq!(entry.summary, "Hamlets reordered");
}

#[sqlx::test]
async fn deactivating_twice_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let first = h.action(Method::POST, &hamlet, "deactivate").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let (audits, jobs) = (h.audit_count("deactivate").await, h.purge_jobs().await);

    let again = h.action(Method::POST, &hamlet, "deactivate").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["is_active"], false);
    assert_eq!(h.audit_count("deactivate").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);

    let back = h.action(Method::POST, &hamlet, "reactivate").await;
    assert_eq!(back.status, StatusCode::OK, "{}", back.body);
    let (audits, jobs) = (h.audit_count("reactivate").await, h.purge_jobs().await);
    let again = h.action(Method::POST, &hamlet, "reactivate").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["is_active"], true);
    assert_eq!(h.audit_count("reactivate").await, audits);
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn hamlet_without_rws_accepts_rts_when_the_level_is_off(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    assert_eq!(h.set_has_rw(false).await.status, StatusCode::OK);
    let rt = h.child_reply(&hamlet, 1).await;
    assert_eq!(rt.status, StatusCode::CREATED, "{}", rt.body);
    assert_eq!(rt.body["level"], "rt");
    let taken = h.child_reply(&hamlet, 1).await;
    assert_eq!(taken.status, StatusCode::CONFLICT);
    assert_eq!(taken.code(), "region_number_taken");
    let tree = h.tree().await;
    assert_eq!(tree["hamlets"][0]["rws"], json!([]));
    assert_eq!(
        tree["hamlets"][0]["rts"],
        json!([{"id": rt.id(), "number": 1, "is_active": true}])
    );
}

#[sqlx::test]
async fn concurrent_rw_creates_keep_numbers_unique(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (a, b) = (h.hamlet("A").await, h.hamlet("B").await);
    let (first, second) = tokio::join!(h.child_reply(&a, 7), h.child_reply(&b, 7));
    let mut statuses = [first.status.as_u16(), second.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    let rws = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM region_units WHERE level = 'rw' AND number = 7"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(rws, 1);
}

#[sqlx::test]
async fn region_writes_purge_the_cache(pool: PgPool) {
    let h = Harness::new(pool).await;
    let mut expected = h.purge_jobs().await;
    let hamlet = h.hamlet("A").await;
    let other = h.hamlet("B").await;
    let rw = h.child(&hamlet, 1).await;
    for step in 0..7 {
        let before = h.purge_jobs().await;
        let reply = match step {
            0 => h.patch(&rw, json!({"number": 2})).await,
            1 => h.action(Method::POST, &rw, "deactivate").await,
            2 => h.action(Method::POST, &rw, "reactivate").await,
            3 => h.action(Method::DELETE, &other, "").await,
            4 => {
                h.send(
                    Method::PUT,
                    "/api/admin/region/hamlets/order",
                    Some(json!({"ids": [hamlet]})),
                )
                .await
            }
            5 => h.child_reply(&rw, 1).await,
            _ => {
                h.send(
                    Method::POST,
                    "/api/admin/region/hamlets",
                    Some(json!({"name": "C"})),
                )
                .await
            }
        };
        assert!(reply.status.is_success(), "step {step}: {}", reply.body);
        assert_eq!(h.purge_jobs().await, before + 1, "step {step}");
        expected = before + 1;
    }
    // Refused writes enqueue nothing.
    assert_eq!(h.child_reply(&rw, 1).await.status, StatusCode::CONFLICT);
    assert_eq!(h.purge_jobs().await, expected);
}

#[sqlx::test]
async fn region_routes_need_village_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h.hamlet("A").await;
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    add_user(&h.pool, "siti", role).await;
    let staff = login(&h.app, "siti").await;
    let unit = format!("/api/admin/region/units/{hamlet}");
    let routes = [
        (Method::GET, "/api/admin/region".to_owned(), None),
        (
            Method::POST,
            "/api/admin/region/hamlets".to_owned(),
            Some(json!({"name": "B"})),
        ),
        (
            Method::POST,
            format!("{unit}/children"),
            Some(json!({"number": 1})),
        ),
        (Method::PATCH, unit.clone(), Some(json!({"name": "B"}))),
        (Method::POST, format!("{unit}/deactivate"), None),
        (Method::POST, format!("{unit}/reactivate"), None),
        (Method::DELETE, unit, None),
        (
            Method::PUT,
            "/api/admin/region/hamlets/order".to_owned(),
            Some(json!({"ids": [hamlet]})),
        ),
    ];
    for (method, uri, body) in routes {
        let reply = h.call(&staff, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let anonymous = h
            .call(
                &Session {
                    cookie: String::new(),
                    csrf: String::new(),
                },
                method.clone(),
                &uri,
                body,
            )
            .await;
        assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert_eq!(h.tree().await["hamlets"].as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn create_child_and_reorder_do_not_deadlock(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.hamlet("A").await;
    let b = h.hamlet("B").await;
    for round in 1..=6 {
        let order = if round % 2 == 0 { [&a, &b] } else { [&b, &a] };
        let (child, reorder) = tokio::join!(
            h.child_reply(&a, round),
            h.send(
                Method::PUT,
                "/api/admin/region/hamlets/order",
                Some(json!({"ids": order})),
            ),
        );
        assert_eq!(
            child.status,
            StatusCode::CREATED,
            "round {round}: {}",
            child.body
        );
        assert_eq!(
            reorder.status,
            StatusCode::NO_CONTENT,
            "round {round}: {}",
            reorder.body
        );
    }
}
