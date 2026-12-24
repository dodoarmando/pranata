mod common;
mod content_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use content_harness::{CONTENT, Harness, Reply, Session, doc};
use http_body_util::BodyExt;
use pranata::{ApiError, content::events, ids::ContentId};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;
use uuid::Uuid;

const EVENTS: &str = "/api/admin/events";
const PUBLIC: &str = "/api/public/events";

/// An event body starting `from_now` after the fixed clock and lasting `lasts`.
fn event(h: &Harness, title: &str, from_now: Duration, lasts: Duration) -> Value {
    let starts_at = h.clock.now_for_test() + from_now;
    json!({
        "title": title,
        "body": doc("Semua warga diundang."),
        "category_id": null,
        "cover_asset_id": null,
        "location": "Balai Desa",
        "starts_at": rfc3339(starts_at),
        "ends_at": rfc3339(starts_at + lasts),
    })
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&time::format_description::well_known::Rfc3339)
        .unwrap()
}

impl Harness {
    async fn event_as(&self, session: &Session, body: Value) -> Reply {
        self.call(session, Method::POST, EVENTS, Some(body)).await
    }

    /// Create an Event as the Administrator; answers it.
    async fn schedule(&self, title: &str, from_now: Duration, lasts: Duration) -> Value {
        let body = event(self, title, from_now, lasts);
        let reply = self.event_as(&self.admin, body).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    /// Create and publish an Event; answers its id.
    async fn schedule_published(&self, title: &str, from_now: Duration, lasts: Duration) -> String {
        let created = self.schedule(title, from_now, lasts).await;
        let id = created["id"].as_str().unwrap().to_owned();
        let reply = self
            .transition(&self.admin, &id, "publish", &created["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        id
    }

    async fn event(&self, session: &Session, id: &str) -> Value {
        let reply = self
            .call(session, Method::GET, &format!("{EVENTS}/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn cancel(&self, session: &Session, id: &str, note: Option<&str>) -> Reply {
        let current = self.event(&self.admin, id).await;
        self.call(
            session,
            Method::POST,
            &format!("{EVENTS}/{id}/cancel"),
            Some(json!({"note": note, "updated_at": current["updated_at"]})),
        )
        .await
    }

    async fn reinstate(&self, session: &Session, id: &str) -> Reply {
        let current = self.event(&self.admin, id).await;
        self.call(
            session,
            Method::POST,
            &format!("{EVENTS}/{id}/reinstate"),
            Some(json!({"updated_at": current["updated_at"]})),
        )
        .await
    }
}

const DAY: Duration = Duration::days(1);
const HOUR: Duration = Duration::hours(1);

#[sqlx::test]
async fn cancelled_event_stays_listed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.schedule_published("Gotong royong", DAY, HOUR).await;
    let jobs = h.purge_jobs().await;

    let reply = h.cancel(&h.admin, &id, Some("Hujan deras")).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["cancelled"], true);
    assert_eq!(reply.body["cancellation_note"], "Hujan deras");
    // A Published Event purges, and the cancellation is one audited update.
    assert_eq!(h.purge_jobs().await, jobs + 1);
    let summary: String = sqlx::query_scalar(
        "SELECT summary FROM audit_entries WHERE object_id = $1 AND action = 'update'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(summary, "Event cancelled");

    let list = h.public(PUBLIC).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body["total"], 1);
    let item = &list.body["items"][0];
    assert_eq!(item["slug"], "gotong-royong");
    assert_eq!(item["cancelled"], true);
    assert_eq!(item["location"], "Balai Desa");
    assert_eq!(item["category"]["name"], "Umum");
    let detail = h.public(&format!("{PUBLIC}/gotong-royong")).await;
    assert_eq!(detail.body["result"], "found");
    assert_eq!(detail.body["item"]["cancelled"], true);
    assert_eq!(detail.body["item"]["cancellation_note"], "Hujan deras");
    assert!(
        detail.body["item"]["html"]
            .as_str()
            .unwrap()
            .contains("Semua warga diundang.")
    );
    // The admin list shows it too.
    let admin = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=event"),
            None,
        )
        .await;
    assert_eq!(admin.body["items"][0]["cancelled"], true);

    let reply = h.reinstate(&h.admin, &id).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["cancelled"], false);
    assert_eq!(reply.body["cancellation_note"], Value::Null);
    assert_eq!(h.purge_jobs().await, jobs + 2);
    let list = h.public(PUBLIC).await;
    assert_eq!(list.body["items"][0]["cancelled"], false);
    let summary: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_entries WHERE object_id = $1 AND summary = 'Event reinstated'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(summary, 1);
}

#[sqlx::test]
async fn admin_list_reports_the_event_location(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.schedule("Senam sehat", DAY, HOUR).await;
    let list = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=event"),
            None,
        )
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body["items"][0]["location"], "Balai Desa");
}

#[sqlx::test]
async fn cancel_twice_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.schedule_published("Rapat", DAY, HOUR).await;
    let reinstated = h.reinstate(&h.admin, &id).await;
    assert_eq!(reinstated.status, StatusCode::CONFLICT);
    assert_eq!(reinstated.code(), "event_not_cancelled");

    assert_eq!(h.cancel(&h.admin, &id, None).await.status, StatusCode::OK);
    let jobs = h.purge_jobs().await;
    let twice = h.cancel(&h.admin, &id, Some("Lagi")).await;
    assert_eq!(twice.status, StatusCode::CONFLICT, "{}", twice.body);
    assert_eq!(twice.code(), "event_cancelled");
    assert_eq!(h.purge_jobs().await, jobs);
    assert_eq!(h.audits(&id, Some("update")).await, 1);

    let long = h.schedule("Lain", DAY, HOUR).await;
    let reply = h
        .cancel(
            &h.admin,
            long["id"].as_str().unwrap(),
            Some(&"a".repeat(201)),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("note", "text_too_long"));
}

#[sqlx::test]
async fn writer_cannot_cancel_a_published_event(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let created = h.event_as(&writer, event(&h, "Senam", DAY, HOUR)).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let id = created.str("id");
    // Their own Draft they may cancel.
    let draft = h.cancel(&writer, &id, None).await;
    assert_eq!(draft.status, StatusCode::OK, "{}", draft.body);
    assert_eq!(h.reinstate(&writer, &id).await.status, StatusCode::OK);

    let current = h.event(&h.admin, &id).await;
    let published = h
        .transition(&h.admin, &id, "publish", &current["updated_at"])
        .await;
    assert_eq!(published.status, StatusCode::OK, "{}", published.body);
    let refused = h.cancel(&writer, &id, None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);
    assert_eq!(refused.code(), "content_not_editable");
    let refused = h.reinstate(&writer, &id).await;
    assert_eq!(refused.code(), "content_not_editable");
    // The edit rule comes before the stale check.
    let stale = h
        .call(
            &writer,
            Method::POST,
            &format!("{EVENTS}/{id}/cancel"),
            Some(json!({"note": null, "updated_at": created.body["updated_at"]})),
        )
        .await;
    assert_eq!(stale.code(), "content_not_editable");
}

#[sqlx::test]
async fn the_admin_list_of_a_time_is_in_the_order_of_the_calendar(pool: PgPool) {
    let h = Harness::new(pool).await;
    // Written in another order than they happen in.
    h.schedule_published("Pekan depan", DAY * 7, HOUR).await;
    h.schedule_published("Besok", DAY, HOUR).await;
    h.schedule_published("Bulan depan", DAY * 30, HOUR).await;
    h.schedule_published("Pekan lalu", DAY * -7, HOUR).await;
    h.schedule_published("Kemarin", -DAY, HOUR).await;

    for (when, expected) in [
        ("upcoming", vec!["Besok", "Pekan depan", "Bulan depan"]),
        ("past", vec!["Kemarin", "Pekan lalu"]),
    ] {
        let reply = h
            .call(
                &h.admin,
                Method::GET,
                &format!("{CONTENT}?kind=event&when={when}"),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        let titles: Vec<_> = reply.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["title"].as_str().unwrap())
            .collect();
        assert_eq!(titles, expected, "{when}");
    }
}

#[sqlx::test]
async fn upcoming_and_past_split_on_the_end_time(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.schedule_published("Berlangsung", -HOUR, Duration::hours(2))
        .await;
    h.schedule_published("Nanti", DAY, HOUR).await;
    h.schedule_published("Lalu", -DAY, HOUR).await;
    let draft = h.schedule("Draf", DAY, HOUR).await;

    let titles = |reply: &Reply| -> Vec<String> {
        reply.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["title"].as_str().unwrap().to_owned())
            .collect()
    };
    // Upcoming by start, earliest first; one running now counts.
    let upcoming = h.public(&format!("{PUBLIC}?when=upcoming")).await;
    assert_eq!(titles(&upcoming), ["Berlangsung", "Nanti"]);
    assert_eq!(upcoming.body["total"], 2);
    assert_eq!(titles(&h.public(PUBLIC).await), ["Berlangsung", "Nanti"]);
    let past = h.public(&format!("{PUBLIC}?when=past")).await;
    assert_eq!(titles(&past), ["Lalu"]);

    // The same split in the admin list.
    for (when, expected) in [("upcoming", 3), ("past", 1)] {
        let reply = h
            .call(
                &h.admin,
                Method::GET,
                &format!("{CONTENT}?kind=event&when={when}"),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body["total"], expected, "{when}");
    }
    let item = &h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=event&when=past"),
            None,
        )
        .await
        .body["items"][0];
    assert!(item["starts_at"].is_string());
    assert!(item["ends_at"].is_string());
    assert_eq!(item["cancelled"], false);
    assert_eq!(item["category"]["name"], "Umum");

    // At the end instant itself an Event is not over yet; a moment later it is.
    h.clock.advance(DAY + HOUR);
    let upcoming = h.public(&format!("{PUBLIC}?when=upcoming")).await;
    assert_eq!(titles(&upcoming), ["Nanti"]);
    h.clock.advance(Duration::SECOND);
    let upcoming = h.public(&format!("{PUBLIC}?when=upcoming")).await;
    assert_eq!(upcoming.body["total"], 0);
    let past = h.public(&format!("{PUBLIC}?when=past")).await;
    assert_eq!(titles(&past), ["Nanti", "Berlangsung", "Lalu"]);
    assert_eq!(draft["status"], "draft");

    let bad = h.public(&format!("{PUBLIC}?when=soon")).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.field_error(), ("when", "invalid"));
}

#[sqlx::test]
async fn public_list_filters_by_category_and_pages_by_nine(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h
        .call(
            &h.admin,
            Method::POST,
            "/api/admin/categories",
            Some(json!({"name": "Olahraga"})),
        )
        .await;
    let mut body = event(&h, "Turnamen", DAY, HOUR);
    body["category_id"] = category.body["id"].clone();
    let created = h.event_as(&h.admin, body).await;
    assert_eq!(created.body["category"]["name"], "Olahraga");
    let transition = h
        .transition(
            &h.admin,
            &created.str("id"),
            "publish",
            &created.body["updated_at"],
        )
        .await;
    assert_eq!(transition.status, StatusCode::OK);
    for n in 1..=9 {
        h.schedule_published(&format!("Acara {n}"), Duration::days(n + 1), HOUR)
            .await;
    }
    let all = h.public(PUBLIC).await;
    assert_eq!(all.body["total"], 10);
    assert_eq!(all.body["items"].as_array().unwrap().len(), 9);
    assert_eq!(all.body["items"][0]["title"], "Turnamen");
    let second = h.public(&format!("{PUBLIC}?page=2")).await;
    assert_eq!(second.body["items"].as_array().unwrap().len(), 1);
    let filtered = h
        .public(&format!("{PUBLIC}?category={}", category.str("id")))
        .await;
    assert_eq!(filtered.body["total"], 1);
    let bad = h.public(&format!("{PUBLIC}?category=bukan")).await;
    assert_eq!(bad.field_error(), ("category", "invalid"));
    let page = h.public(&format!("{PUBLIC}?page=0")).await;
    assert_eq!(page.field_error(), ("page", "invalid"));
    let none = h
        .public(&format!("{PUBLIC}?category={}", Uuid::new_v4()))
        .await;
    assert_eq!(none.body["total"], 0);
}

#[sqlx::test]
async fn null_category_is_umum(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.schedule("Posyandu", DAY, HOUR).await;
    assert_eq!(created["category"]["name"], "Umum");
    let umum: Uuid = sqlx::query_scalar("SELECT id FROM categories WHERE is_builtin")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(created["category"]["id"], umum.to_string());
    assert_eq!(created["cancelled"], false);
    assert_eq!(created["location"], "Balai Desa");
    assert_eq!(
        h.audits(created["id"].as_str().unwrap(), Some("create"))
            .await,
        1
    );
}

#[sqlx::test]
async fn end_not_after_start_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    for lasts in [Duration::ZERO, -HOUR] {
        let reply = h.event_as(&h.admin, event(&h, "Salah", DAY, lasts)).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{lasts}");
        assert_eq!(reply.field_error(), ("ends_at", "range_invalid"));
    }
    let created = h.schedule("Benar", DAY, HOUR).await;
    let mut body = event(&h, "Benar", DAY, Duration::ZERO);
    body["updated_at"] = created["updated_at"].clone();
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{EVENTS}/{}", created["id"].as_str().unwrap()),
            Some(body),
        )
        .await;
    assert_eq!(reply.field_error(), ("ends_at", "range_invalid"));

    let mut blank = event(&h, "Kosong", DAY, HOUR);
    blank["location"] = json!("  ");
    let reply = h.event_as(&h.admin, blank).await;
    assert_eq!(reply.field_error(), ("location", "location_length"));
    let mut malformed = event(&h, "Salah", DAY, HOUR);
    malformed["starts_at"] = json!("besok");
    let reply = h.event_as(&h.admin, malformed).await;
    // A timestamp that is not RFC 3339 is not a JSON body of this shape.
    assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{}", reply.body);
    assert_eq!(reply.code(), "invalid_json");
}

#[sqlx::test]
async fn pending_cover_blocks_publish(pool: PgPool) {
    let h = Harness::new(pool).await;
    let pending = h.asset("image", "pending").await;
    let mut body = event(&h, "Berfoto", DAY, HOUR);
    body["cover_asset_id"] = json!(pending);
    let created = h.event_as(&h.admin, body).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["cover"]["id"], pending.to_string());
    let id = created.str("id");
    let reply = h
        .transition(&h.admin, &id, "publish", &created.body["updated_at"])
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.code(), "cover_not_ready");

    sqlx::query("UPDATE media_assets SET status = 'ready' WHERE id = $1")
        .bind(pending)
        .execute(&h.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO media_variants (asset_id, width, path, bytes) VALUES ($1, 480, $2, 10)",
    )
    .bind(pending)
    .bind(format!("public/ab/{pending}-480.webp"))
    .execute(&h.pool)
    .await
    .unwrap();
    let reply = h
        .transition(&h.admin, &id, "publish", &created.body["updated_at"])
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let list = h.public(PUBLIC).await;
    assert_eq!(list.body["items"][0]["cover"]["id"], pending.to_string());

    let document = h.asset("document", "ready").await;
    let mut body = event(&h, "Bukan foto", DAY, HOUR);
    body["cover_asset_id"] = json!(document);
    let reply = h.event_as(&h.admin, body).await;
    assert_eq!(reply.field_error(), ("cover_asset_id", "photo_not_image"));
}

#[sqlx::test]
async fn put_needs_every_key_and_follows_the_edit_rules(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.schedule("Lomba", DAY, HOUR).await;
    let id = created["id"].as_str().unwrap().to_owned();
    let uri = format!("{EVENTS}/{id}");
    let mut body = event(&h, "Lomba", DAY, HOUR);
    body["updated_at"] = created["updated_at"].clone();
    body.as_object_mut().unwrap().remove("category_id");
    body.as_object_mut().unwrap().remove("cover_asset_id");
    let reply = h.call(&h.admin, Method::PUT, &uri, Some(body)).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(
        reply.body["errors"],
        json!([
            {"field": "category_id", "code": "required"},
            {"field": "cover_asset_id", "code": "required"},
        ])
    );

    // A Draft edit is audited and not purged; the same values again change nothing.
    let jobs = h.purge_jobs().await;
    let mut body = event(&h, "Lomba 17-an", DAY, HOUR);
    body["updated_at"] = created["updated_at"].clone();
    let saved = h
        .call(&h.admin, Method::PUT, &uri, Some(body.clone()))
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    assert_eq!(saved.body["title"], "Lomba 17-an");
    assert_eq!(h.purge_jobs().await, jobs);
    body["updated_at"] = saved.body["updated_at"].clone();
    let again = h
        .call(&h.admin, Method::PUT, &uri, Some(body.clone()))
        .await;
    assert_eq!(again.body["updated_at"], saved.body["updated_at"]);
    assert_eq!(h.audits(&id, Some("update")).await, 1);

    // A stale save is 409; editing a Published Event purges and keeps a cancellation.
    body["updated_at"] = created["updated_at"].clone();
    let stale = h
        .call(&h.admin, Method::PUT, &uri, Some(body.clone()))
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "stale_write");
    let published = h
        .transition(&h.admin, &id, "publish", &saved.body["updated_at"])
        .await;
    assert_eq!(published.status, StatusCode::OK);
    assert_eq!(
        h.cancel(&h.admin, &id, Some("Ditunda")).await.status,
        StatusCode::OK
    );
    let jobs = h.purge_jobs().await;
    let current = h.event(&h.admin, &id).await;
    body["location"] = json!("Lapangan");
    body["updated_at"] = current["updated_at"].clone();
    let live = h.call(&h.admin, Method::PUT, &uri, Some(body)).await;
    assert_eq!(live.status, StatusCode::OK, "{}", live.body);
    assert_eq!(live.body["cancelled"], true);
    assert_eq!(live.body["cancellation_note"], "Ditunda");
    assert_eq!(h.purge_jobs().await, jobs + 1);
}

#[sqlx::test]
async fn public_events_are_404_before_setup(pool: PgPool) {
    let app = pranata::app(common::test_state(pool));
    for uri in [
        PUBLIC,
        "/api/public/events?when=soon",
        "/api/public/events/rapat",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(body["code"], "village_not_initialized", "{uri}");
    }
}

#[sqlx::test]
async fn drafts_are_never_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.schedule("Draf", DAY, HOUR).await;
    assert_eq!(h.public(PUBLIC).await.body["total"], 0);
    assert_eq!(
        h.public(&format!("{PUBLIC}/draf")).await.status,
        StatusCode::NOT_FOUND
    );
}

#[sqlx::test]
async fn public_read_rechecks_the_status(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.schedule_published("Rapat", DAY, HOUR).await;
    let content_id = ContentId(Uuid::parse_str(&id).unwrap());
    let read = events::public_event(&h.pool, content_id, "localhost").await;
    assert_eq!(read.unwrap().slug, "rapat");

    // What the public detail reads after its Slug resolved: an item
    // unpublished or deleted in between is 404, never a 500.
    let current = h.event(&h.admin, &id).await;
    h.transition(&h.admin, &id, "unpublish", &current["updated_at"])
        .await;
    let unpublished = events::public_event(&h.pool, content_id, "localhost").await;
    assert!(matches!(unpublished, Err(ApiError::NotFound("not_found"))));
    sqlx::query("DELETE FROM content_items WHERE id = $1")
        .bind(content_id.0)
        .execute(&h.pool)
        .await
        .unwrap();
    let deleted = events::public_event(&h.pool, content_id, "localhost").await;
    assert!(matches!(deleted, Err(ApiError::NotFound("not_found"))));
}

#[sqlx::test]
async fn a_published_event_cannot_take_a_pending_cover(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.schedule_published("Berfoto", DAY, HOUR).await;
    let current = h.event(&h.admin, &id).await;
    let pending = h.asset("image", "pending").await;
    let jobs = h.purge_jobs().await;
    let mut body = event(&h, "Berfoto", DAY, HOUR);
    body["cover_asset_id"] = json!(pending);
    body["updated_at"] = current["updated_at"].clone();
    let reply = h
        .call(&h.admin, Method::PUT, &format!("{EVENTS}/{id}"), Some(body))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.code(), "cover_not_ready");
    assert_eq!(h.event(&h.admin, &id).await["cover"], current["cover"]);
    assert_eq!(h.purge_jobs().await, jobs);
}
