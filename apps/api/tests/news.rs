mod common;
mod content_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode},
};
use content_harness::{Harness, NEWS, doc, post};
use http_body_util::BodyExt;
use pranata::{ApiError, content::news, ids::ContentId};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

#[sqlx::test]
async fn null_category_is_umum(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Kabar", "Isi.").await;
    assert_eq!(created["category"]["name"], "Umum");
    let umum: Uuid = sqlx::query_scalar("SELECT id FROM categories WHERE is_builtin")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(created["category"]["id"], umum.to_string());
    let audits = h
        .audits(created["id"].as_str().unwrap(), Some("create"))
        .await;
    assert_eq!(audits, 1);
}

#[sqlx::test]
async fn public_list_shows_published_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    let long = "kata ".repeat(60);
    let published = h.create(&h.admin, "Terbit", &long).await;
    h.create(&h.admin, "Draf", "Isi.").await;
    h.publish(published["id"].as_str().unwrap()).await;

    let reply = h.public("/api/public/news").await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["total"], 1);
    let item = &reply.body["items"][0];
    assert_eq!(item["slug"], "terbit");
    assert_eq!(item["title"], "Terbit");
    assert_eq!(item["category"]["name"], "Umum");
    assert_eq!(item["cover"], Value::Null);
    assert!(item["published_at"].is_string());
    let excerpt = item["excerpt"].as_str().unwrap();
    assert!(excerpt.chars().count() <= 160, "{excerpt}");
    assert!(excerpt.ends_with('…'));

    let other = Uuid::new_v4();
    let filtered = h
        .public(&format!("/api/public/news?category={other}"))
        .await;
    assert_eq!(filtered.body["total"], 0);
    let bad = h.public("/api/public/news?page=0").await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.field_error(), ("page", "invalid"));
    let draft = h.public("/api/public/news/draf").await;
    assert_eq!(draft.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn public_list_pages_by_nine(pool: PgPool) {
    let h = Harness::new(pool).await;
    for n in 1..=10 {
        let created = h.create(&h.admin, &format!("Kabar {n}"), "Isi.").await;
        h.publish(created["id"].as_str().unwrap()).await;
    }
    let first = h.public("/api/public/news").await;
    assert_eq!(first.body["total"], 10);
    assert_eq!(first.body["items"].as_array().unwrap().len(), 9);
    assert_eq!(first.body["items"][0]["title"], "Kabar 10");
    let second = h.public("/api/public/news?page=2").await;
    assert_eq!(second.body["items"][0]["title"], "Kabar 1");
}

#[sqlx::test]
async fn public_detail_renders_sanitised_html(pool: PgPool) {
    let h = Harness::new(pool).await;
    let body = json!({"type": "doc", "content": [{"type": "paragraph", "content": [
        {"type": "text", "text": "jahat", "marks": [
            {"type": "link", "attrs": {"href": "javascript:alert(1)"}}
        ]},
        {"type": "text", "text": " dan "},
        {"type": "text", "text": "profil", "marks": [
            {"type": "link", "attrs": {"href": "http://localhost:3000/profil"}}
        ]},
    ]}]});
    let reply = h
        .call(
            &h.admin,
            Method::POST,
            NEWS,
            Some(json!({
                "title": "Tautan",
                "body": body,
                "category_id": null,
                "cover_asset_id": null,
                "cover_caption": null,
            })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    h.publish(reply.body["id"].as_str().unwrap()).await;

    let public = h.public("/api/public/news/tautan").await;
    assert_eq!(public.body["result"], "found");
    let html = public.body["item"]["html"].as_str().unwrap();
    assert!(!html.contains("javascript"), "{html}");
    assert!(html.contains("jahat"), "{html}");
    // A link to the site itself is not marked nofollow.
    assert!(
        html.contains(r#"<a href="http://localhost:3000/profil" rel="noopener noreferrer" "#),
        "{html}"
    );
}

#[sqlx::test]
async fn empty_body_cannot_be_published(pool: PgPool) {
    let h = Harness::new(pool).await;
    let empty = json!({"type": "doc", "content": [{"type": "paragraph"}]});
    let mut input = post("Kosong", "");
    input["body"] = empty;
    let created = h.call(&h.admin, Method::POST, NEWS, Some(input)).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let id = created.str("id");
    let jobs = h.purge_jobs().await;
    let reply = h
        .transition(&h.admin, &id, "publish", &created.body["updated_at"])
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.field_error(), ("body", "body_required"));
    assert_eq!(h.news(&h.admin, &id).await["status"], "draft");
    assert_eq!(h.purge_jobs().await, jobs);
    assert_eq!(h.audits(&id, Some("publish")).await, 0);
}

#[sqlx::test]
async fn pending_cover_blocks_publish(pool: PgPool) {
    let h = Harness::new(pool).await;
    let pending = h.asset("image", "pending").await;
    let mut input = post("Bersampul", "Isi.");
    input["cover_asset_id"] = json!(pending);
    input["cover_caption"] = json!("  Foto kegiatan  ");
    let created = h.call(&h.admin, Method::POST, NEWS, Some(input)).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    // The editor sees the pending cover, with no variants yet.
    assert_eq!(created.body["cover"]["id"], pending.to_string());
    assert_eq!(created.body["cover"]["variants"], json!([]));
    assert_eq!(created.body["cover_caption"], "Foto kegiatan");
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
    h.publish(&id).await;
    let public = h.public("/api/public/news/bersampul").await;
    assert_eq!(public.body["item"]["cover"]["variants"][0]["width"], 480);
    assert_eq!(public.body["item"]["cover_caption"], "Foto kegiatan");
    let list = h.public("/api/public/news").await;
    assert_eq!(list.body["items"][0]["cover"]["id"], pending.to_string());
}

#[sqlx::test]
async fn unknown_category_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let mut input = post("Kabar", "Isi.");
    input["category_id"] = json!(Uuid::new_v4());
    let reply = h.call(&h.admin, Method::POST, NEWS, Some(input)).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("category_id", "category_not_found"));

    let document = h.asset("document", "ready").await;
    let mut input = post(" ", "Isi.");
    input["cover_asset_id"] = json!(document);
    input["cover_caption"] = json!("a".repeat(201));
    input["body"] = json!({"type": "paragraph"});
    let reply = h.call(&h.admin, Method::POST, NEWS, Some(input)).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    let errors: Vec<(String, String)> = reply.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["field"].as_str().unwrap().to_owned(),
                e["code"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    for expected in [
        ("title", "title_length"),
        ("body", "body_invalid"),
        ("cover_caption", "text_too_long"),
        ("cover_asset_id", "photo_not_image"),
    ] {
        assert!(
            errors.contains(&(expected.0.to_owned(), expected.1.to_owned())),
            "{expected:?} in {errors:?}"
        );
    }
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM content_items")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

#[sqlx::test]
async fn deleting_a_used_category_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h
        .call(
            &h.admin,
            Method::POST,
            "/api/admin/categories",
            Some(json!({"name": "Pertanian"})),
        )
        .await;
    assert_eq!(category.status, StatusCode::CREATED);
    let mut input = post("Panen", "Isi.");
    input["category_id"] = category.body["id"].clone();
    let created = h.call(&h.admin, Method::POST, NEWS, Some(input)).await;
    assert_eq!(created.body["category"]["name"], "Pertanian");
    let reply = h
        .call(
            &h.admin,
            Method::DELETE,
            &format!("/api/admin/categories/{}", category.str("id")),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.code(), "category_in_use");
}

#[sqlx::test]
async fn editor_body_round_trips(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Kabar", "Isi pertama.").await;
    assert_eq!(created["body"], doc("Isi pertama."));
    let search: String =
        sqlx::query_scalar("SELECT search_text FROM content_items WHERE id = $1::uuid")
            .bind(created["id"].as_str().unwrap())
            .fetch_one(&h.pool)
            .await
            .unwrap();
    assert_eq!(search, "Kabar\nIsi pertama.\nUmum");
}

#[sqlx::test]
async fn public_read_rechecks_the_status(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Kabar", "Isi.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    h.publish(&id).await;
    let content_id = ContentId(Uuid::parse_str(&id).unwrap());
    let read = news::public_post(&h.pool, content_id, "localhost").await;
    assert_eq!(read.unwrap().slug, "kabar");

    // What the public detail reads after its Slug resolved: an item
    // unpublished or deleted in between is not found, never served or 500.
    h.moved(&h.admin, &id, "unpublish").await;
    let unpublished = news::public_post(&h.pool, content_id, "localhost").await;
    assert!(matches!(unpublished, Err(ApiError::NotFound("not_found"))));
    sqlx::query("DELETE FROM content_items WHERE id = $1")
        .bind(content_id.0)
        .execute(&h.pool)
        .await
        .unwrap();
    let deleted = news::public_post(&h.pool, content_id, "localhost").await;
    assert!(matches!(deleted, Err(ApiError::NotFound("not_found"))));
}

#[sqlx::test]
async fn put_needs_every_key(pool: PgPool) {
    let h = Harness::new(pool).await;
    let pending = h.asset("image", "ready").await;
    let mut input = post("Kabar", "Isi.");
    input["cover_asset_id"] = json!(pending);
    let created = h.call(&h.admin, Method::POST, NEWS, Some(input)).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let id = created.str("id");
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{NEWS}/{id}"),
            Some(json!({
                "title": "Kabar",
                "body": doc("Isi."),
                "cover_caption": null,
                "updated_at": created.body["updated_at"],
            })),
        )
        .await;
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
    // The cover is still there.
    assert_eq!(
        h.news(&h.admin, &id).await["cover"]["id"],
        pending.to_string()
    );
}

#[sqlx::test]
async fn public_news_is_404_before_setup(pool: PgPool) {
    let app = pranata::app(common::test_state(pool));
    for uri in [
        "/api/public/news",
        "/api/public/news?page=0",
        "/api/public/news/kabar",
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
async fn a_published_post_cannot_be_saved_without_text(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Kabar", "Isi.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    h.publish(&id).await;
    let current = h.news(&h.admin, &id).await;
    let jobs = h.purge_jobs().await;
    let mut input = post("Kabar", "");
    input["body"] = json!({"type": "doc", "content": [{"type": "paragraph"}]});
    input["updated_at"] = current["updated_at"].clone();
    let reply = h
        .call(&h.admin, Method::PUT, &format!("{NEWS}/{id}"), Some(input))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.field_error(), ("body", "body_required"));
    assert_eq!(h.news(&h.admin, &id).await["body"], current["body"]);
    assert_eq!(h.purge_jobs().await, jobs);
}
