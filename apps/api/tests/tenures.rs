mod common;

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{FixedClock, test_state_with_clock};
use http_body_util::BodyExt;
use pranata::{
    auth,
    region_codes::VillageCode,
    village::{self, SetupChoices},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery";
/// The Village date of `FixedClock::new()` (08:00 UTC is 15:00 WIB).
const TODAY: &str = "2026-11-25";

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

    fn field_error(&self) -> (&str, &str) {
        (
            self.body["errors"][0]["field"].as_str().unwrap_or_default(),
            self.body["errors"][0]["code"].as_str().unwrap_or_default(),
        )
    }
}

struct Harness {
    pool: PgPool,
    app: Router,
    cookie: String,
    csrf: String,
}

impl Harness {
    async fn new(pool: PgPool) -> Self {
        Self::with_clock(pool, FixedClock::new()).await
    }

    async fn with_clock(pool: PgPool, clock: Arc<FixedClock>) -> Self {
        let state = test_state_with_clock(pool.clone(), clock);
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
        let hash = auth::password::hash_password(PASSWORD).unwrap();
        sqlx::query!(
            "INSERT INTO users (username, display_name, password_hash, role_id)
             VALUES ('budi', 'budi', $1, $2)",
            hash,
            role.0
        )
        .execute(&pool)
        .await
        .unwrap();
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": "budi", "password": PASSWORD}).to_string(),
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
        Self {
            pool,
            app,
            cookie,
            csrf,
        }
    }

    async fn send(&self, method: Method, uri: &str, body: Option<Value>) -> Reply {
        let mut request = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header(header::COOKIE, &self.cookie);
        if method != Method::GET {
            request = request.header("x-csrf-token", &self.csrf);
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

    async fn public(&self, uri: &str) -> Reply {
        let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn village_head(&self) -> String {
        sqlx::query_scalar!("SELECT id FROM positions WHERE kind = 'village_head'")
            .fetch_one(&self.pool)
            .await
            .unwrap()
            .to_string()
    }

    async fn other_position(&self, name: &str) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/admin/positions",
                Some(json!({"kind": "other", "name": name})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn official(&self, name: &str) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/admin/officials",
                Some(json!({"name": name, "nipd": null, "photo_asset_id": null})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn tenure(
        &self,
        position: &str,
        official: &str,
        kind: &str,
        starts_on: &str,
        ends_on: Option<&str>,
    ) -> Reply {
        self.send(
            Method::POST,
            "/api/admin/tenures",
            Some(json!({
                "position_id": position,
                "official_id": official,
                "kind": kind,
                "starts_on": starts_on,
                "ends_on": ends_on,
                "decree_number": null,
            })),
        )
        .await
    }

    async fn created(
        &self,
        position: &str,
        official: &str,
        kind: &str,
        starts_on: &str,
        ends_on: Option<&str>,
    ) -> String {
        let reply = self
            .tenure(position, official, kind, starts_on, ends_on)
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn end(&self, id: &str, ends_on: &str) -> Reply {
        self.send(
            Method::POST,
            &format!("/api/admin/tenures/{id}/end"),
            Some(json!({"ends_on": ends_on})),
        )
        .await
    }

    async fn active_rows(&self, position: &str) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM tenures
               WHERE position_id = $1::text::uuid AND ends_on IS NULL"#,
            position
        )
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    async fn audit_count(&self, action: &str, summary: &str) -> i64 {
        sqlx::query_scalar!(
            r#"SELECT count(*) AS "n!" FROM audit_entries
               WHERE object_type = 'tenure' AND action = $1 AND summary = $2"#,
            action,
            summary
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

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .map(std::borrow::Cow::into_owned)
}

#[sqlx::test]
async fn one_active_tenure_per_position(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    h.created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    for kind in ["definitive", "appointee", "acting"] {
        let reply = h.tenure(&head, &sari, kind, "2026-01-01", None).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{kind}: {}", reply.body);
        assert_eq!(reply.code(), "position_has_active_tenure");
    }
    assert_eq!(h.active_rows(&head).await, 1);

    // The database refuses it too, whatever the application does.
    let mut tx = h.pool.begin().await.unwrap();
    sqlx::query("SET LOCAL ROLE pranata_app")
        .execute(&mut *tx)
        .await
        .unwrap();
    let err = sqlx::query(
        "INSERT INTO tenures (position_id, official_id, kind, starts_on)
         VALUES ($1::text::uuid, $2::text::uuid, 'acting', '2026-01-01')",
    )
    .bind(&head)
    .bind(&sari)
    .execute(&mut *tx)
    .await
    .unwrap_err();
    assert_eq!(sqlstate(&err).as_deref(), Some("23505"));
    assert_eq!(
        err.as_database_error().and_then(|e| e.constraint()),
        Some("tenures_one_active_per_position")
    );
}

#[sqlx::test]
async fn concurrent_tenures_keep_one_active(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    let (a, b) = tokio::join!(
        h.tenure(&head, &budi, "definitive", "2026-01-01", None),
        h.tenure(&head, &sari, "acting", "2026-02-01", None),
    );
    let mut statuses = [a.status.as_u16(), b.status.as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [201, 409]);
    assert_eq!(h.active_rows(&head).await, 1);
}

#[sqlx::test]
async fn ending_frees_the_position(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    let first = h
        .created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    // The successor may start on the day the predecessor ends.
    let ended = h.end(&first, TODAY).await;
    assert_eq!(ended.status, StatusCode::OK, "{}", ended.body);
    assert_eq!(ended.body["ends_on"], TODAY);
    h.created(&head, &sari, "appointee", TODAY, None).await;
    assert_eq!(h.active_rows(&head).await, 1);

    // A one-day Tenure ended on the day another one starts is the same.
    let other = h.other_position("Sekretaris Desa").await;
    let held = h
        .created(&other, &budi, "definitive", "2020-01-01", None)
        .await;
    assert_eq!(h.end(&held, TODAY).await.status, StatusCode::OK);
    assert_eq!(h.active_rows(&other).await, 0);
    h.created(&other, &sari, "acting", TODAY, None).await;

    let again = h.end(&held, TODAY).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.code(), "tenure_ended");
    assert_eq!(h.audit_count("update", "Tenure ended").await, 2);
}

#[sqlx::test]
async fn past_tenures_may_not_overlap(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    h.created(&head, &budi, "definitive", "2015-06-01", Some("2021-05-31"))
        .await;
    h.created(&head, &sari, "definitive", "2021-06-01", None)
        .await;
    let reply = h
        .tenure(&head, &budi, "acting", "2020-01-01", Some("2020-12-31"))
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "tenure_overlaps");
    // Sharing exactly the handover day is allowed.
    h.created(&head, &budi, "acting", "2014-01-01", Some("2015-06-01"))
        .await;
    // Two days, or the same start day, are not.
    for (start, end) in [("2013-01-01", "2014-01-02"), ("2014-01-01", "2014-01-01")] {
        let reply = h.tenure(&head, &budi, "acting", start, Some(end)).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{start}");
        assert_eq!(reply.code(), "tenure_overlaps", "{start}");
    }
    // Another Position is not affected.
    let other = h.other_position("Bendahara").await;
    h.created(
        &other,
        &budi,
        "definitive",
        "2020-01-01",
        Some("2020-12-31"),
    )
    .await;
}

#[sqlx::test]
async fn dates_cannot_be_in_the_future(pool: PgPool) {
    let clock = FixedClock::new();
    // 23:30 UTC on the 25th is already the 26th in WIB.
    clock.advance(Duration::hours(15) + Duration::minutes(30));
    let h = Harness::with_clock(pool, clock).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let tomorrow = h
        .tenure(&head, &budi, "definitive", "2026-11-27", None)
        .await;
    assert_eq!(tomorrow.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(tomorrow.field_error(), ("starts_on", "date_in_future"));
    let ends = h
        .tenure(&head, &budi, "definitive", "2026-01-01", Some("2026-11-27"))
        .await;
    assert_eq!(ends.field_error(), ("ends_on", "date_in_future"));
    let reversed = h
        .tenure(&head, &budi, "definitive", "2026-05-01", Some("2026-04-30"))
        .await;
    assert_eq!(reversed.field_error(), ("ends_on", "range_invalid"));
    // The Village's today is the 26th, not the 25th in UTC.
    h.created(&head, &budi, "definitive", "2026-11-26", None)
        .await;
}

#[sqlx::test]
async fn an_official_may_hold_two_positions(pool: PgPool) {
    let h = Harness::new(pool).await;
    let finance = h.other_position("Kaur Keuangan").await;
    let planning = h.other_position("Kaur Perencanaan").await;
    let budi = h.official("Budi").await;
    h.created(&finance, &budi, "definitive", "2024-01-01", None)
        .await;
    h.created(&planning, &budi, "acting", "2025-01-01", None)
        .await;
    let list = h.send(Method::GET, "/api/admin/officials", None).await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(
        list.body[0]["positions"],
        json!(["Kaur Keuangan", "Kaur Perencanaan"])
    );
    let positions = h.send(Method::GET, "/api/admin/positions", None).await;
    assert_eq!(positions.body[1]["current"]["official"]["name"], "Budi");
    assert_eq!(positions.body[1]["current"]["kind"], "definitive");
    assert_eq!(positions.body[1]["current"]["starts_on"], "2024-01-01");
}

#[sqlx::test]
async fn tenures_are_never_deleted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let id = h
        .created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    let route = h
        .send(Method::DELETE, &format!("/api/admin/tenures/{id}"), None)
        .await;
    assert!(
        matches!(
            route.status,
            StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
        ),
        "{}",
        route.status
    );
    for statement in ["DELETE FROM tenures", "TRUNCATE tenures"] {
        let mut tx = h.pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE pranata_app")
            .execute(&mut *tx)
            .await
            .unwrap();
        let err = sqlx::query(statement).execute(&mut *tx).await.unwrap_err();
        assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{statement}");
    }
}

#[sqlx::test]
async fn village_head_reports_current_then_last(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let empty = pranata::government::village_head(&h.pool).await.unwrap();
    assert!(empty.current.is_none() && empty.last.is_none());

    let id = h
        .created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    let held = pranata::government::village_head(&h.pool).await.unwrap();
    assert_eq!(held.current.unwrap().official.name, "Budi");
    assert!(held.last.is_none());

    assert_eq!(h.end(&id, "2026-06-30").await.status, StatusCode::OK);
    let after = pranata::government::village_head(&h.pool).await.unwrap();
    assert!(after.current.is_none());
    let last = serde_json::to_value(after.last.unwrap()).unwrap();
    assert_eq!(last["official"]["name"], "Budi");
    assert_eq!(last["starts_on"], "2021-06-01");
    assert_eq!(last["ends_on"], "2026-06-30");
}

#[sqlx::test]
async fn tenure_writes_are_audited_and_purge_the_cache(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let before = h.purge_jobs().await;
    let id = h
        .created(&head, &budi, "appointee", "2025-01-01", None)
        .await;
    let patched = h
        .send(
            Method::PATCH,
            &format!("/api/admin/tenures/{id}"),
            Some(json!({"kind": "definitive", "decree_number": "SK 12/2025"})),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.body);
    assert_eq!(patched.body["kind"], "definitive");
    assert_eq!(patched.body["decree_number"], "SK 12/2025");
    // ends_on changes only on a Tenure that has ended.
    let early = h
        .send(
            Method::PATCH,
            &format!("/api/admin/tenures/{id}"),
            Some(json!({"ends_on": "2026-01-01"})),
        )
        .await;
    assert_eq!(early.field_error(), ("ends_on", "invalid"));
    assert_eq!(h.end(&id, "2026-01-01").await.status, StatusCode::OK);
    let fixed = h
        .send(
            Method::PATCH,
            &format!("/api/admin/tenures/{id}"),
            Some(json!({"ends_on": "2026-02-01"})),
        )
        .await;
    assert_eq!(fixed.body["ends_on"], "2026-02-01");
    assert_eq!(h.audit_count("create", "Created tenure of Budi").await, 1);
    assert_eq!(h.audit_count("update", "Updated tenure of Budi").await, 2);
    assert_eq!(h.audit_count("update", "Tenure ended").await, 1);
    assert_eq!(h.purge_jobs().await - before, 4);

    let missing = h
        .send(
            Method::POST,
            &format!("/api/admin/tenures/{}/end", Uuid::new_v4()),
            Some(json!({"ends_on": TODAY})),
        )
        .await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.code(), "tenure_not_found");
}

impl Harness {
    async fn patch_tenure(&self, id: &str, body: Value) -> Reply {
        self.send(
            Method::PATCH,
            &format!("/api/admin/tenures/{id}"),
            Some(body),
        )
        .await
    }
}

#[sqlx::test]
async fn clearing_the_end_reopens_the_tenure(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let id = h
        .created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    assert_eq!(h.end(&id, TODAY).await.status, StatusCode::OK);
    assert_eq!(h.active_rows(&head).await, 0);

    // Leaving ends_on out keeps the Tenure ended.
    let kept = h.patch_tenure(&id, json!({"decree_number": "SK 1"})).await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.body);
    assert_eq!(kept.body["ends_on"], TODAY);

    let purges = h.purge_jobs().await;
    let reopened = h.patch_tenure(&id, json!({"ends_on": null})).await;
    assert_eq!(reopened.status, StatusCode::OK, "{}", reopened.body);
    assert_eq!(reopened.body["ends_on"], Value::Null);
    assert_eq!(h.active_rows(&head).await, 1);
    assert_eq!(h.purge_jobs().await, purges + 1);
    let changes = sqlx::query_scalar!(
        r#"SELECT changes AS "changes!" FROM audit_entries
           WHERE object_type = 'tenure' AND action = 'update'
           ORDER BY id DESC LIMIT 1"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(changes[0]["field"], "ends_on");
    assert_eq!(changes[0]["before"], TODAY);
    assert_eq!(changes[0]["after"], Value::Null);

    // An open Tenure stays open and nothing more is recorded.
    let (audits, purges) = (
        h.audit_count("update", "Updated tenure of Budi").await,
        h.purge_jobs().await,
    );
    let again = h.patch_tenure(&id, json!({"ends_on": null})).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(h.active_rows(&head).await, 1);
    assert_eq!(
        h.audit_count("update", "Updated tenure of Budi").await,
        audits
    );
    assert_eq!(h.purge_jobs().await, purges);
}

#[sqlx::test]
async fn reopening_beside_an_active_tenure_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    let first = h
        .created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    assert_eq!(h.end(&first, "2023-01-01").await.status, StatusCode::OK);
    h.created(&head, &sari, "definitive", "2023-01-01", None)
        .await;

    let reopened = h.patch_tenure(&first, json!({"ends_on": null})).await;
    assert_eq!(reopened.status, StatusCode::CONFLICT, "{}", reopened.body);
    assert_eq!(reopened.code(), "position_has_active_tenure");
    assert_eq!(h.active_rows(&head).await, 1);

    // Reopening into the days another Tenure covers is refused too.
    let other = h.other_position("Sekretaris Desa").await;
    let early = h
        .created(
            &other,
            &budi,
            "definitive",
            "2020-01-01",
            Some("2021-01-01"),
        )
        .await;
    h.created(
        &other,
        &sari,
        "definitive",
        "2021-06-01",
        Some("2022-01-01"),
    )
    .await;
    let reopened = h.patch_tenure(&early, json!({"ends_on": null})).await;
    assert_eq!(reopened.status, StatusCode::CONFLICT, "{}", reopened.body);
    assert_eq!(reopened.code(), "tenure_overlaps");
    assert_eq!(h.active_rows(&other).await, 0);
}

#[sqlx::test]
async fn reopening_needs_an_active_position_and_official(pool: PgPool) {
    let h = Harness::new(pool).await;
    let post = h.other_position("Bendahara").await;
    let budi = h.official("Budi").await;
    let id = h
        .created(&post, &budi, "definitive", "2020-01-01", Some("2021-01-01"))
        .await;
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/officials/{budi}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let reopened = h.patch_tenure(&id, json!({"ends_on": null})).await;
    assert_eq!(reopened.status, StatusCode::CONFLICT, "{}", reopened.body);
    assert_eq!(reopened.code(), "official_inactive");

    let on = h
        .send(
            Method::POST,
            &format!("/api/admin/officials/{budi}/reactivate"),
            None,
        )
        .await;
    assert_eq!(on.status, StatusCode::OK, "{}", on.body);
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/positions/{post}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let reopened = h.patch_tenure(&id, json!({"ends_on": null})).await;
    assert_eq!(reopened.status, StatusCode::CONFLICT, "{}", reopened.body);
    assert_eq!(reopened.code(), "position_inactive");
    assert_eq!(h.active_rows(&post).await, 0);
}

#[sqlx::test]
async fn inactive_positions_and_officials_hold_no_tenure(pool: PgPool) {
    let h = Harness::new(pool).await;
    let post = h.other_position("Bendahara").await;
    let budi = h.official("Budi").await;
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/positions/{post}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    let reply = h
        .tenure(&post, &budi, "definitive", "2026-01-01", None)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT);
    assert_eq!(reply.code(), "position_inactive");
    let live = h.other_position("Kaur Umum").await;
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/officials/{budi}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    let reply = h
        .tenure(&live, &budi, "definitive", "2026-01-01", None)
        .await;
    assert_eq!(reply.code(), "official_inactive");
}

#[sqlx::test]
async fn listing_orders_active_by_position_and_ended_by_end_date(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let post = h.other_position("Bendahara").await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    h.created(&post, &sari, "definitive", "2024-01-01", None)
        .await;
    h.created(&head, &budi, "definitive", "2021-06-01", None)
        .await;
    h.created(&head, &budi, "definitive", "2010-01-01", Some("2012-01-01"))
        .await;
    h.created(&head, &sari, "acting", "2013-01-01", Some("2015-01-01"))
        .await;
    let active = h
        .send(Method::GET, "/api/admin/tenures?status=active", None)
        .await;
    let titles: Vec<&str> = active
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["position"]["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Kepala Desa", "Bendahara"]);
    let ended = h
        .send(Method::GET, "/api/admin/tenures?status=ended", None)
        .await;
    let ends: Vec<&str> = ended
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["ends_on"].as_str().unwrap())
        .collect();
    assert_eq!(ends, ["2015-01-01", "2012-01-01"]);
    let bad = h
        .send(Method::GET, "/api/admin/tenures?status=old", None)
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[sqlx::test]
async fn public_government_lists_holders_vacancies_and_past_heads(pool: PgPool) {
    let h = Harness::new(pool).await;
    let head = h.village_head().await;
    let held = h.other_position("Sekretaris Desa").await;
    let _vacant = h.other_position("Bendahara").await;
    let budi = h.official("Budi").await;
    let sari = h.official("Sari").await;
    let tono = h.official("Tono").await;
    h.created(&head, &budi, "definitive", "2010-01-01", Some("2015-12-31"))
        .await;
    h.created(&head, &sari, "appointee", "2016-01-01", Some("2021-05-31"))
        .await;
    h.created(&head, &tono, "definitive", "2021-06-01", None)
        .await;
    h.created(&held, &budi, "acting", "2024-03-01", None).await;

    let reply = h.public("/api/public/government").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["head"]["title"], "Kepala Desa");
    assert_eq!(reply.body["head"]["official"]["name"], "Tono");
    assert_eq!(reply.body["head"]["since"], "2021-06-01");
    let officials = reply.body["officials"].as_array().unwrap();
    assert_eq!(officials.len(), 2);
    assert_eq!(officials[0]["title"], "Sekretaris Desa");
    assert_eq!(officials[0]["kind"], "acting");
    assert_eq!(officials[0]["official"]["name"], "Budi");
    assert_eq!(officials[1]["title"], "Bendahara");
    assert!(officials[1]["official"].is_null());
    assert!(officials[1]["kind"].is_null());
    assert!(officials[1]["since"].is_null());
    let past = reply.body["past_village_heads"].as_array().unwrap();
    assert_eq!(past.len(), 2);
    assert_eq!(past[0]["name"], "Sari");
    assert_eq!(past[0]["kind"], "appointee");
    assert_eq!(past[0]["ends_on"], "2021-05-31");
    assert_eq!(past[1]["name"], "Budi");
}

#[sqlx::test]
async fn public_government_needs_an_initialised_village(pool: PgPool) {
    let app = pranata::app(test_state_with_clock(pool, FixedClock::new()));
    let request = Request::builder()
        .uri("/api/public/government")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn region_tree_shows_hamlet_heads(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h
        .send(
            Method::POST,
            "/api/admin/region/hamlets",
            Some(json!({"name": "I Cikadu"})),
        )
        .await
        .id();
    let position = h
        .send(
            Method::POST,
            "/api/admin/positions",
            Some(json!({"kind": "hamlet_head", "hamlet_id": hamlet})),
        )
        .await
        .id();
    let budi = h.official("Budi").await;
    let tree = h.send(Method::GET, "/api/admin/region", None).await;
    assert!(tree.body["hamlets"][0]["head"].is_null(), "{}", tree.body);
    h.created(&position, &budi, "definitive", "2024-01-01", None)
        .await;
    let tree = h.send(Method::GET, "/api/admin/region", None).await;
    assert_eq!(tree.body["hamlets"][0]["head"]["name"], "Budi");
    // A held head Position keeps its Hamlet from being deactivated.
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.code(), "position_has_active_tenure");
}

#[sqlx::test]
async fn hamlet_head_of_inactive_hamlet_cannot_get_a_tenure(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h
        .send(
            Method::POST,
            "/api/admin/region/hamlets",
            Some(json!({"name": "I Cikadu"})),
        )
        .await
        .id();
    let position = h
        .send(
            Method::POST,
            "/api/admin/positions",
            Some(json!({"kind": "hamlet_head", "hamlet_id": hamlet})),
        )
        .await
        .id();
    let budi = h.official("Budi").await;
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    let reply = h
        .tenure(&position, &budi, "definitive", "2026-01-01", None)
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.code(), "position_inactive");
    assert_eq!(h.active_rows(&position).await, 0);
}

#[sqlx::test]
async fn head_position_of_inactive_hamlet_is_neither_public_nor_active(pool: PgPool) {
    let h = Harness::new(pool).await;
    let hamlet = h
        .send(
            Method::POST,
            "/api/admin/region/hamlets",
            Some(json!({"name": "I Cikadu"})),
        )
        .await
        .id();
    let position = h
        .send(
            Method::POST,
            "/api/admin/positions",
            Some(json!({"kind": "hamlet_head", "hamlet_id": hamlet})),
        )
        .await
        .id();
    let before = h.public("/api/public/government").await;
    let titles = |reply: &Reply| -> Vec<String> {
        reply.body["officials"]
            .as_array()
            .unwrap()
            .iter()
            .map(|official| official["title"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(titles(&before), ["Kepala Dusun I Cikadu"]);

    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{hamlet}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);

    let after = h.public("/api/public/government").await;
    assert_eq!(after.status, StatusCode::OK, "{}", after.body);
    assert!(titles(&after).is_empty(), "{}", after.body);
    let positions = h.send(Method::GET, "/api/admin/positions", None).await;
    let listed = positions
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["id"] == position.as_str())
        .unwrap()
        .clone();
    assert_eq!(listed["is_active"], false, "{listed}");
}
