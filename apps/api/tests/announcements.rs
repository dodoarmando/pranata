mod common;
mod content_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use content_harness::{CONTENT, Harness, doc};
use http_body_util::BodyExt;
use pranata::{ApiError, content::announcements, ids::ContentId};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;
use uuid::Uuid;

const ANNOUNCEMENTS: &str = "/api/admin/announcements";
const PUBLIC: &str = "/api/public/announcements";

fn announcement(title: &str, starts_on: &str, ends_on: &str) -> Value {
    json!({
        "title": title,
        "body": doc("Isi pengumuman."),
        "starts_on": starts_on,
        "ends_on": ends_on,
    })
}

/// Move the fixed clock to `instant` (RFC 3339).
fn set_clock(h: &Harness, instant: &str) {
    let target = OffsetDateTime::parse(instant, &Rfc3339).unwrap();
    h.clock.advance(target - h.clock.now_for_test());
}

impl Harness {
    async fn announce(&self, title: &str, starts_on: &str, ends_on: &str) -> Value {
        let reply = self
            .call(
                &self.admin,
                Method::POST,
                ANNOUNCEMENTS,
                Some(announcement(title, starts_on, ends_on)),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    /// Create and publish an Announcement; answers its id.
    async fn announce_published(&self, title: &str, starts_on: &str, ends_on: &str) -> String {
        let created = self.announce(title, starts_on, ends_on).await;
        let id = created["id"].as_str().unwrap().to_owned();
        let reply = self
            .transition(&self.admin, &id, "publish", &created["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        id
    }
}

#[sqlx::test]
async fn shown_only_within_its_period(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.announce_published("Kerja bakti", "2026-12-01", "2026-12-03")
        .await;

    // Village time zone is WIB (UTC+7); 05:00 UTC is noon the same day.
    for (now, shown) in [
        ("2026-11-30T05:00:00Z", false),
        ("2026-12-01T05:00:00Z", true),
        ("2026-12-02T05:00:00Z", true),
        ("2026-12-03T05:00:00Z", true),
        ("2026-12-04T05:00:00Z", false),
    ] {
        set_clock(&h, now);
        let list = h.public(PUBLIC).await;
        assert_eq!(list.status, StatusCode::OK, "{now}: {}", list.body);
        let detail = h.public(&format!("{PUBLIC}/kerja-bakti")).await;
        if shown {
            assert_eq!(list.body.as_array().unwrap().len(), 1, "{now}");
            assert_eq!(detail.status, StatusCode::OK, "{now}: {}", detail.body);
            assert_eq!(detail.body["result"], "found");
            assert!(
                detail.body["item"]["html"]
                    .as_str()
                    .unwrap()
                    .contains("Isi pengumuman."),
                "{now}"
            );
        } else {
            assert_eq!(list.body, json!([]), "{now}");
            assert_eq!(detail.status, StatusCode::NOT_FOUND, "{now}");
            assert_eq!(detail.code(), "not_found");
        }
    }

    set_clock(&h, "2026-12-02T05:00:00Z");
    let item = &h.public(PUBLIC).await.body[0];
    assert_eq!(item["slug"], "kerja-bakti");
    assert_eq!(item["title"], "Kerja bakti");
    assert_eq!(item["excerpt"], "Isi pengumuman.");
    assert_eq!(item["starts_on"], "2026-12-01");
    assert_eq!(item["ends_on"], "2026-12-03");
}

#[sqlx::test]
async fn announcement_ends_at_midnight_village_time(pool: PgPool) {
    let h = Harness::new(pool).await;
    sqlx::query("UPDATE village SET time_zone = 'Asia/Jayapura'")
        .execute(&h.pool)
        .await
        .unwrap();
    h.announce_published("Berakhir", "2026-12-01", "2026-12-03")
        .await;
    h.announce_published("Dimulai", "2026-12-04", "2026-12-06")
        .await;

    let slugs = |body: &Value| -> Vec<String> {
        body.as_array()
            .unwrap()
            .iter()
            .map(|item| item["slug"].as_str().unwrap().to_owned())
            .collect()
    };
    // 23:59:59 WIT on 3 December is 14:59:59 UTC.
    set_clock(&h, "2026-12-03T14:59:59Z");
    assert_eq!(slugs(&h.public(PUBLIC).await.body), ["berakhir"]);
    // Midnight WIT: the first has ended and the second begins.
    set_clock(&h, "2026-12-03T15:00:00Z");
    assert_eq!(slugs(&h.public(PUBLIC).await.body), ["dimulai"]);
    let ended = h.public(&format!("{PUBLIC}/berakhir")).await;
    assert_eq!(ended.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn newest_start_comes_first(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.announce_published("Lama", "2026-11-10", "2026-12-10")
        .await;
    h.announce_published("Baru", "2026-11-24", "2026-12-10")
        .await;
    let list = h.public(PUBLIC).await;
    assert_eq!(list.body[0]["slug"], "baru");
    assert_eq!(list.body[1]["slug"], "lama");
}

#[sqlx::test]
async fn effect_filter_in_the_admin_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    // The clock starts on 25 November 2026, 15:00 in the Village.
    h.announce("Usai", "2026-11-01", "2026-11-24").await;
    h.announce("Berlaku", "2026-11-25", "2026-11-25").await;
    h.announce("Nanti", "2026-11-26", "2026-11-30").await;

    for (effect, title) in [
        ("current", "Berlaku"),
        ("upcoming", "Nanti"),
        ("ended", "Usai"),
    ] {
        let reply = h
            .call(
                &h.admin,
                Method::GET,
                &format!("{CONTENT}?kind=announcement&effect={effect}"),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body["total"], 1, "{effect}");
        let item = &reply.body["items"][0];
        assert_eq!(item["title"], title, "{effect}");
        assert!(item["starts_on"].is_string());
        assert!(item["ends_on"].is_string());
        // Counts ignore the effect filter.
        assert_eq!(reply.body["counts"]["draft"], 3);
    }
    let all = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=announcement"),
            None,
        )
        .await;
    assert_eq!(all.body["total"], 3);

    let bad = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=announcement&effect=soon"),
            None,
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.field_error(), ("effect", "invalid"));

    // The editor reports the effect too.
    let id = h.announce("Satu hari", "2026-11-25", "2026-11-25").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let detail = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{ANNOUNCEMENTS}/{id}"),
            None,
        )
        .await;
    assert_eq!(detail.body["effect"], "current");
}

#[sqlx::test]
async fn end_before_start_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h
        .call(
            &h.admin,
            Method::POST,
            ANNOUNCEMENTS,
            Some(announcement("Terbalik", "2026-12-05", "2026-12-04")),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("ends_on", "range_invalid"));

    // One day is fine, and so are dates in the past.
    let created = h.announce("Sehari", "2020-01-01", "2020-01-01").await;
    let mut body = announcement("Sehari", "2026-12-05", "2026-12-04");
    body["updated_at"] = created["updated_at"].clone();
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{ANNOUNCEMENTS}/{}", created["id"].as_str().unwrap()),
            Some(body),
        )
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("ends_on", "range_invalid"));

    let malformed = h
        .call(
            &h.admin,
            Method::POST,
            ANNOUNCEMENTS,
            Some(announcement("Salah", "kemarin", "2026-12-04")),
        )
        .await;
    assert_eq!(malformed.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(malformed.field_error(), ("starts_on", "invalid"));
}

#[sqlx::test]
async fn drafts_are_never_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    let draft = h.announce("Draf", "2026-11-24", "2026-11-26").await;
    let submitted = h.announce("Diajukan", "2026-11-24", "2026-11-26").await;
    let reply = h
        .transition(
            &h.admin,
            submitted["id"].as_str().unwrap(),
            "submit",
            &submitted["updated_at"],
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.public(PUBLIC).await.body, json!([]));
    for slug in ["draf", "diajukan"] {
        let detail = h.public(&format!("{PUBLIC}/{slug}")).await;
        assert_eq!(detail.status, StatusCode::NOT_FOUND, "{slug}");
    }
    assert_eq!(draft["status"], "draft");

    // Unpublishing takes it off again.
    let id = h
        .announce_published("Terbit", "2026-11-24", "2026-11-26")
        .await;
    assert_eq!(h.public(PUBLIC).await.body.as_array().unwrap().len(), 1);
    let current = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{ANNOUNCEMENTS}/{id}"),
            None,
        )
        .await;
    let reply = h
        .transition(&h.admin, &id, "unpublish", &current.body["updated_at"])
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.public(PUBLIC).await.body, json!([]));
}

#[sqlx::test]
async fn edits_follow_the_workflow_rules(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let created = h
        .call(
            &writer,
            Method::POST,
            ANNOUNCEMENTS,
            Some(announcement("Awal", "2026-12-01", "2026-12-03")),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["can_edit"], true);
    let id = created.str("id");
    let uri = format!("{ANNOUNCEMENTS}/{id}");
    let mut body = announcement("Ubah", "2026-12-01", "2026-12-04");
    body["updated_at"] = created.body["updated_at"].clone();

    // A Draft edit changes nothing public: audited, not purged.
    let jobs = h.purge_jobs().await;
    let saved = h.call(&writer, Method::PUT, &uri, Some(body.clone())).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    assert_eq!(saved.body["ends_on"], "2026-12-04");
    assert_eq!(h.purge_jobs().await, jobs);
    assert_eq!(h.audits(&id, Some("create")).await, 1);
    assert_eq!(h.audits(&id, Some("update")).await, 1);

    // Saving the same values again records nothing.
    body["updated_at"] = saved.body["updated_at"].clone();
    let again = h.call(&writer, Method::PUT, &uri, Some(body.clone())).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["updated_at"], saved.body["updated_at"]);
    assert_eq!(h.audits(&id, Some("update")).await, 1);

    // Once Published, only a publisher edits, and that purges.
    let reply = h
        .transition(&h.admin, &id, "publish", &saved.body["updated_at"])
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let stale = body.clone();
    let refused = h.call(&writer, Method::PUT, &uri, Some(stale)).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN);
    assert_eq!(refused.code(), "content_not_editable");
    let jobs = h.purge_jobs().await;
    let current = h.call(&h.admin, Method::GET, &uri, None).await;
    body["title"] = json!("Diubah penerbit");
    body["updated_at"] = current.body["updated_at"].clone();
    let live = h.call(&h.admin, Method::PUT, &uri, Some(body)).await;
    assert_eq!(live.status, StatusCode::OK, "{}", live.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
}

#[sqlx::test]
async fn public_announcements_are_404_before_setup(pool: PgPool) {
    let app = pranata::app(common::test_state(pool));
    for uri in [PUBLIC, "/api/public/announcements/kerja-bakti"] {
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
async fn public_read_rechecks_status_and_period(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h
        .announce_published("Kerja bakti", "2026-11-24", "2026-11-26")
        .await;
    let content_id = ContentId(Uuid::parse_str(&id).unwrap());
    let day = |day: u8| time::Date::from_calendar_date(2026, time::Month::November, day).unwrap();
    let read = announcements::public_announcement(&h.pool, content_id, "localhost", day(25)).await;
    assert_eq!(read.unwrap().slug, "kerja-bakti");

    // What the public detail reads after its Slug resolved: an item that
    // ended, was unpublished or was deleted in between is 404, never a 500.
    let ended = announcements::public_announcement(&h.pool, content_id, "localhost", day(27)).await;
    assert!(matches!(ended, Err(ApiError::NotFound("not_found"))));
    let current = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{ANNOUNCEMENTS}/{id}"),
            None,
        )
        .await;
    h.transition(&h.admin, &id, "unpublish", &current.body["updated_at"])
        .await;
    let unpublished =
        announcements::public_announcement(&h.pool, content_id, "localhost", day(25)).await;
    assert!(matches!(unpublished, Err(ApiError::NotFound("not_found"))));
    sqlx::query("DELETE FROM content_items WHERE id = $1")
        .bind(content_id.0)
        .execute(&h.pool)
        .await
        .unwrap();
    let deleted =
        announcements::public_announcement(&h.pool, content_id, "localhost", day(25)).await;
    assert!(matches!(deleted, Err(ApiError::NotFound("not_found"))));
}

#[sqlx::test]
async fn ended_announcement_old_slug_is_not_moved(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h
        .announce_published("Kerja bakti", "2026-12-01", "2026-12-03")
        .await;
    sqlx::query(
        "INSERT INTO slug_redirects (kind, slug, item_id) VALUES ('announcement', 'kerja-lama', $1::uuid)",
    )
    .bind(&id)
    .execute(&h.pool)
    .await
    .unwrap();

    // In effect: the old address moves to the current one.
    set_clock(&h, "2026-12-02T05:00:00Z");
    let moved = h.public(&format!("{PUBLIC}/kerja-lama")).await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    assert_eq!(
        moved.body,
        json!({"result": "moved", "slug": "kerja-bakti"})
    );

    // Ended or not yet started: a redirect would lead to a 404.
    for now in ["2026-11-30T05:00:00Z", "2026-12-04T05:00:00Z"] {
        set_clock(&h, now);
        let old = h.public(&format!("{PUBLIC}/kerja-lama")).await;
        assert_eq!(old.status, StatusCode::NOT_FOUND, "{now}: {}", old.body);
        assert_eq!(old.code(), "not_found");
    }
}
