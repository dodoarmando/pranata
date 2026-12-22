mod common;
mod content_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use content_harness::{Harness, doc};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;

const PUBLIC: &str = "/api/public/sitemap";

impl Harness {
    /// POST `body` to an admin collection; answers the created item.
    async fn add(&self, path: &str, body: Value) -> Value {
        let created = self.call(&self.admin, Method::POST, path, Some(body)).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
        created.body
    }

    /// Create and publish an item; answers its slug.
    async fn add_published(&self, path: &str, body: Value) -> String {
        let created = self.add(path, body).await;
        let reply = self
            .transition(
                &self.admin,
                created["id"].as_str().unwrap(),
                "publish",
                &created["updated_at"],
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body["slug"].as_str().unwrap().to_owned()
    }

    async fn sitemap(&self) -> Vec<(String, String)> {
        let reply = self.public(PUBLIC).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| {
                OffsetDateTime::parse(entry["updated_at"].as_str().unwrap(), &Rfc3339).unwrap();
                (
                    entry["kind"].as_str().unwrap().to_owned(),
                    entry["slug"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }
}

fn announcement(title: &str, starts_on: &str, ends_on: &str) -> Value {
    json!({"title": title, "body": doc("Isi."), "starts_on": starts_on, "ends_on": ends_on})
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap()
}

#[sqlx::test]
async fn sitemap_lists_published_items_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    let news = h
        .add_published(
            "/api/admin/news-posts",
            content_harness::post("Berita terbit", "Isi."),
        )
        .await;
    let page = h
        .add_published(
            "/api/admin/pages",
            json!({"title": "Halaman terbit", "body": doc("Isi."), "parent_menu": "profile"}),
        )
        .await;
    let starts_at = h.clock.now_for_test() + Duration::days(3);
    let event = h
        .add_published(
            "/api/admin/events",
            json!({"title": "Acara terbit", "body": doc("Isi."), "category_id": null,
                   "cover_asset_id": null, "location": "Balai",
                   "starts_at": rfc3339(starts_at),
                   "ends_at": rfc3339(starts_at + Duration::hours(1))}),
        )
        .await;
    let today = h.clock.now_for_test().date().to_string();
    let announcement = h
        .add_published(
            "/api/admin/announcements",
            announcement("Pengumuman terbit", &today, &today),
        )
        .await;
    h.add(
        "/api/admin/news-posts",
        content_harness::post("Berita draf", "Isi."),
    )
    .await;
    h.add(
        "/api/admin/pages",
        json!({"title": "Halaman draf", "body": doc("Isi."), "parent_menu": "profile"}),
    )
    .await;

    let mut entries = h.sitemap().await;
    entries.sort();
    let mut expected = vec![
        ("news_post".to_owned(), news),
        ("page".to_owned(), page),
        ("event".to_owned(), event),
        ("announcement".to_owned(), announcement),
    ];
    expected.sort();
    assert_eq!(entries, expected);
}

#[sqlx::test]
async fn sitemap_drops_announcements_out_of_period(pool: PgPool) {
    let h = Harness::new(pool).await;
    let day = |offset: i64| {
        (h.clock.now_for_test() + Duration::days(offset))
            .date()
            .to_string()
    };
    let current = h
        .add_published(
            "/api/admin/announcements",
            announcement("Sedang berlaku", &day(-1), &day(1)),
        )
        .await;
    h.add_published(
        "/api/admin/announcements",
        announcement("Sudah lewat", &day(-10), &day(-5)),
    )
    .await;
    let upcoming = h
        .add_published(
            "/api/admin/announcements",
            announcement("Belum mulai", &day(5), &day(7)),
        )
        .await;
    let entry = |slug: &String| ("announcement".to_owned(), slug.clone());
    assert_eq!(h.sitemap().await, [entry(&current)]);

    // The fixed clock moves on: the first has ended, the last is not yet.
    h.clock.advance(Duration::days(3));
    assert_eq!(h.sitemap().await.len(), 0);
    h.clock.advance(Duration::days(3));
    assert_eq!(h.sitemap().await, [entry(&upcoming)]);
}

#[sqlx::test]
async fn submitted_items_are_left_out(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h
        .add(
            "/api/admin/news-posts",
            content_harness::post("Berita diajukan", "Isi."),
        )
        .await;
    let reply = h
        .transition(
            &h.admin,
            created["id"].as_str().unwrap(),
            "submit",
            &created["updated_at"],
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.sitemap().await.len(), 0);
}

#[sqlx::test]
async fn albums_are_listed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let album = h
        .add(
            "/api/admin/albums",
            json!({"title": "Album terbit", "description": "Kegiatan warga.",
                   "held_on": "2026-08-17"}),
        )
        .await;
    let id = album["id"].as_str().unwrap();
    let photo = h.asset("image", "ready").await;
    let added = h
        .call(
            &h.admin,
            Method::POST,
            &format!("/api/admin/albums/{id}/photos"),
            Some(json!({"asset_ids": [photo]})),
        )
        .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    let published = h
        .transition(&h.admin, id, "publish", &added.body["updated_at"])
        .await;
    assert_eq!(published.status, StatusCode::OK, "{}", published.body);
    assert_eq!(
        h.sitemap().await,
        [("album".to_owned(), "album-terbit".to_owned())]
    );
}

#[sqlx::test]
async fn unpublished_items_are_left_out(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h
        .add(
            "/api/admin/news-posts",
            content_harness::post("Berita ditarik", "Isi."),
        )
        .await;
    let id = created["id"].as_str().unwrap();
    let published = h.publish(id).await;
    assert_eq!(h.sitemap().await.len(), 1);
    let reply = h
        .transition(&h.admin, id, "unpublish", &published["updated_at"])
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.sitemap().await.len(), 0);
}

#[sqlx::test]
async fn the_cut_drops_the_oldest_items_whatever_their_kind(pool: PgPool) {
    let h = Harness::new(pool).await;
    // One more than the sitemap holds: the oldest is of the kind that sorts
    // first by name, the newest of one that sorts last.
    sqlx::query(
        "INSERT INTO content_items
             (kind, title, slug, status, author_id, published_at, first_published_at, updated_at)
         SELECT kind, slug, slug, 'published', (SELECT id FROM users WHERE username = 'budi'),
                at, at, at
         FROM (
             SELECT 'news_post' AS kind, 'berita-' || n AS slug,
                    timestamptz '2025-01-01' + n * interval '1 second' AS at
             FROM generate_series(1, $1 - 1) AS n
             UNION ALL SELECT 'album', 'tertua', timestamptz '2024-01-01'
             UNION ALL SELECT 'page', 'terbaru', timestamptz '2026-01-01'
         ) AS items",
    )
    .bind(pranata::sitemap::LIMIT)
    .execute(&h.pool)
    .await
    .unwrap();

    let entries = h.sitemap().await;
    assert_eq!(
        i64::try_from(entries.len()).unwrap(),
        pranata::sitemap::LIMIT
    );
    assert_eq!(entries[0], ("page".to_owned(), "terbaru".to_owned()));
    assert!(!entries.iter().any(|(_, slug)| slug == "tertua"));
}

#[sqlx::test]
async fn sitemap_before_setup_is_404(pool: PgPool) {
    let app = pranata::app(common::test_state(pool));
    let response = app
        .oneshot(Request::builder().uri(PUBLIC).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
