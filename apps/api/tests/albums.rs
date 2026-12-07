mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use content_harness::{CONTENT, Harness, Reply, Session};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const ALBUMS: &str = "/api/admin/albums";
const PUBLIC: &str = "/api/public/albums";
const SIGN_IN: &str = "/api/public/sign-in-photos";

fn album(title: &str) -> Value {
    json!({"title": title, "description": "Kegiatan warga.", "held_on": "2026-08-17"})
}

impl Harness {
    async fn make_album(&self, session: &Session, title: &str) -> String {
        let reply = self
            .call(session, Method::POST, ALBUMS, Some(album(title)))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body["id"].as_str().unwrap().to_owned()
    }

    async fn get_album(&self, id: &str) -> Value {
        let reply = self
            .call(&self.admin, Method::GET, &format!("{ALBUMS}/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn add_photos(&self, session: &Session, id: &str, assets: &[Uuid]) -> Reply {
        self.call(
            session,
            Method::POST,
            &format!("{ALBUMS}/{id}/photos"),
            Some(json!({"asset_ids": assets})),
        )
        .await
    }

    async fn caption(&self, session: &Session, id: &str, asset: Uuid, caption: Value) -> Reply {
        self.call(
            session,
            Method::PATCH,
            &format!("{ALBUMS}/{id}/photos/{asset}"),
            Some(json!({"caption": caption})),
        )
        .await
    }

    async fn remove_photo(&self, session: &Session, id: &str, asset: Uuid) -> Reply {
        self.call(
            session,
            Method::DELETE,
            &format!("{ALBUMS}/{id}/photos/{asset}"),
            None,
        )
        .await
    }

    async fn reorder_photos(&self, session: &Session, id: &str, order: &[Uuid]) -> Reply {
        self.call(
            session,
            Method::PUT,
            &format!("{ALBUMS}/{id}/photos/order"),
            Some(json!({"ids": order})),
        )
        .await
    }

    async fn publish_album(&self, id: &str) {
        let current = self.get_album(id).await;
        let reply = self
            .transition(&self.admin, id, "publish", &current["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    /// A published album with one ready photo; answers its id and the photo.
    async fn published_album(&self, title: &str) -> (String, Uuid) {
        let id = self.make_album(&self.admin, title).await;
        let photo = self.asset("image", "ready").await;
        let added = self.add_photos(&self.admin, &id, &[photo]).await;
        assert_eq!(added.status, StatusCode::OK, "{}", added.body);
        self.publish_album(&id).await;
        (id, photo)
    }
}

fn photo_ids(album: &Value) -> Vec<String> {
    album["photos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|photo| photo["asset"]["id"].as_str().unwrap().to_owned())
        .collect()
}

fn ids(assets: &[Uuid]) -> Vec<String> {
    assets.iter().map(Uuid::to_string).collect()
}

#[sqlx::test]
async fn album_needs_a_ready_photo_to_publish(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Tujuh belasan").await;
    let current = h.get_album(&id).await;
    assert_eq!(current["status"], "draft");
    assert_eq!(current["photos"], json!([]));
    assert_eq!(current["can_edit"], true);

    let empty = h
        .transition(&h.admin, &id, "publish", &current["updated_at"])
        .await;
    assert_eq!(empty.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(empty.code(), "album_empty");

    let pending = h.asset("image", "pending").await;
    h.add_photos(&h.admin, &id, &[pending]).await;
    let still = h
        .transition(&h.admin, &id, "publish", &current["updated_at"])
        .await;
    assert_eq!(still.code(), "album_empty", "{}", still.body);

    let ready = h.asset("image", "ready").await;
    h.add_photos(&h.admin, &id, &[ready]).await;
    h.publish_album(&id).await;
    let published = h.get_album(&id).await;
    assert_eq!(published["status"], "published");
    assert_eq!(published["slug"], "tujuh-belasan");
}

#[sqlx::test]
async fn photos_keep_their_order_and_captions(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Gotong royong").await;
    let (a, b, c) = (
        h.asset("image", "ready").await,
        h.asset("image", "ready").await,
        h.asset("image", "ready").await,
    );
    let added = h.add_photos(&h.admin, &id, &[a, b, c]).await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.body);
    assert_eq!(photo_ids(&added.body), ids(&[a, b, c]));
    let stamp = h.get_album(&id).await["updated_at"].clone();

    let captioned = h.caption(&h.admin, &id, b, json!("  Kerja bakti  ")).await;
    assert_eq!(captioned.status, StatusCode::NO_CONTENT);
    let moved = h.reorder_photos(&h.admin, &id, &[c, a, b]).await;
    assert_eq!(moved.status, StatusCode::NO_CONTENT);

    let current = h.get_album(&id).await;
    assert_eq!(photo_ids(&current), ids(&[c, a, b]));
    assert_eq!(current["photos"][2]["caption"], "Kerja bakti");
    assert_eq!(current["photos"][0]["caption"], Value::Null);
    assert_eq!(current["photos"][0]["asset"]["status"], "ready");
    // Photo writes never make an open form stale.
    assert_eq!(current["updated_at"], stamp);

    let cleared = h.caption(&h.admin, &id, b, Value::Null).await;
    assert_eq!(cleared.status, StatusCode::NO_CONTENT);
    assert_eq!(h.get_album(&id).await["photos"][2]["caption"], Value::Null);
    let long = h.caption(&h.admin, &id, b, json!("x".repeat(201))).await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(long.field_error(), ("caption", "text_too_long"));
    let missing = h
        .call(
            &h.admin,
            Method::PATCH,
            &format!("{ALBUMS}/{id}/photos/{b}"),
            Some(json!({})),
        )
        .await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing.field_error(), ("caption", "required"));

    let short = h.reorder_photos(&h.admin, &id, &[c, a]).await;
    assert_eq!(short.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(short.code(), "order_mismatch");

    let stranger = Uuid::new_v4();
    let unknown = h.caption(&h.admin, &id, stranger, json!("x")).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.code(), "album_photo_not_found");
    let gone = h.remove_photo(&h.admin, &id, stranger).await;
    assert_eq!(gone.code(), "album_photo_not_found");

    let removed = h.remove_photo(&h.admin, &id, a).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(photo_ids(&h.get_album(&id).await), ids(&[c, b]));
    let again = h.remove_photo(&h.admin, &id, a).await;
    assert_eq!(again.code(), "album_photo_not_found");

    // One Update entry per photo write, and the reorder is named as such.
    let reordered: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM audit_entries
         WHERE object_type = 'album' AND object_id = $1 AND summary = 'Album photos reordered'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(reordered, 1);
    // create + add + caption + reorder + clear + remove.
    assert_eq!(h.audits(&id, None).await, 6);
}

#[sqlx::test]
async fn duplicate_photo_is_ignored(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Posyandu").await;
    let (a, b) = (
        h.asset("image", "ready").await,
        h.asset("image", "ready").await,
    );
    h.add_photos(&h.admin, &id, &[a]).await;
    let audits = h.audits(&id, Some("update")).await;

    let again = h.add_photos(&h.admin, &id, &[a, a, b, b]).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(photo_ids(&again.body), ids(&[a, b]));
    assert_eq!(h.audits(&id, Some("update")).await, audits + 1);

    // Nothing new: nothing recorded.
    let nothing = h.add_photos(&h.admin, &id, &[b, a]).await;
    assert_eq!(nothing.status, StatusCode::OK);
    assert_eq!(photo_ids(&nothing.body), ids(&[a, b]));
    assert_eq!(h.audits(&id, Some("update")).await, audits + 1);
}

#[sqlx::test]
async fn document_cannot_be_a_photo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Arsip").await;
    let document = h.asset("document", "ready").await;
    let image = h.asset("image", "ready").await;
    let reply = h.add_photos(&h.admin, &id, &[image, document]).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("asset_ids", "photo_not_image"));
    let unknown = h.add_photos(&h.admin, &id, &[Uuid::new_v4()]).await;
    assert_eq!(unknown.field_error(), ("asset_ids", "photo_not_image"));
    assert_eq!(h.get_album(&id).await["photos"], json!([]));
}

#[sqlx::test]
async fn three_hundred_photos_at_most(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Panen raya").await;
    sqlx::query(
        "WITH made AS (
             INSERT INTO media_assets (sha256, kind, mime, original_name, bytes, status, created_by)
             SELECT sha256(convert_to(g::text, 'UTF8')), 'image', 'image/jpeg', 'a.jpg', 10,
                    'ready', (SELECT id FROM users LIMIT 1)
             FROM generate_series(1, 300) g RETURNING id)
         INSERT INTO album_photos (album_id, asset_id, position)
         SELECT $1::uuid, id, row_number() OVER () FROM made",
    )
    .bind(&id)
    .execute(&h.pool)
    .await
    .unwrap();
    let one_more = h.asset("image", "ready").await;
    let reply = h.add_photos(&h.admin, &id, &[one_more]).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("asset_ids", "too_many_photos"));
    let many: Vec<Uuid> = (0..301).map(|_| Uuid::new_v4()).collect();
    let big = h.add_photos(&h.admin, &id, &many).await;
    assert_eq!(big.field_error(), ("asset_ids", "too_many_photos"));
}

#[sqlx::test]
async fn public_album_hides_pending_photos(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Lomba desa").await;
    let (pending, ready) = (
        h.asset("image", "pending").await,
        h.asset("image", "ready").await,
    );
    h.add_photos(&h.admin, &id, &[pending, ready]).await;
    h.caption(&h.admin, &id, ready, json!("Pemenang")).await;

    assert_eq!(
        h.public(&format!("{PUBLIC}/lomba-desa")).await.status,
        StatusCode::NOT_FOUND
    );
    h.publish_album(&id).await;

    let found = h.public(&format!("{PUBLIC}/lomba-desa")).await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.body);
    assert_eq!(found.body["result"], "found");
    let item = &found.body["item"];
    assert_eq!(item["title"], "Lomba desa");
    assert_eq!(item["description"], "Kegiatan warga.");
    assert_eq!(item["held_on"], "2026-08-17");
    let photos = item["photos"].as_array().unwrap();
    assert_eq!(photos.len(), 1);
    assert_eq!(photos[0]["photo"]["id"], ready.to_string());
    assert_eq!(photos[0]["caption"], "Pemenang");

    let list = h.public(PUBLIC).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body["total"], 1);
    let entry = &list.body["items"][0];
    assert_eq!(entry["slug"], "lomba-desa");
    assert_eq!(entry["photo_count"], 1);
    assert_eq!(entry["cover"]["id"], ready.to_string());
    assert_eq!(entry["held_on"], "2026-08-17");

    let current = h.get_album(&id).await;
    h.transition(&h.admin, &id, "unpublish", &current["updated_at"])
        .await;
    assert_eq!(
        h.public(&format!("{PUBLIC}/lomba-desa")).await.status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(h.public(PUBLIC).await.body["total"], 0);
}

#[sqlx::test]
async fn public_list_pages_by_twelve(pool: PgPool) {
    let h = Harness::new(pool).await;
    for n in 1..=13 {
        h.published_album(&format!("Album {n}")).await;
    }
    let first = h.public(PUBLIC).await;
    assert_eq!(first.body["total"], 13);
    assert_eq!(first.body["items"].as_array().unwrap().len(), 12);
    assert_eq!(first.body["items"][0]["title"], "Album 13");
    let second = h.public(&format!("{PUBLIC}?page=2")).await;
    assert_eq!(second.body["items"][0]["title"], "Album 1");
    let bad = h.public(&format!("{PUBLIC}?page=0")).await;
    assert_eq!(bad.field_error(), ("page", "invalid"));
}

#[sqlx::test]
async fn admin_list_carries_cover_and_count(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.make_album(&h.admin, "Tanpa foto").await;
    let (pending, ready) = (
        h.asset("image", "pending").await,
        h.asset("image", "ready").await,
    );
    let other = h.make_album(&h.admin, "Dengan foto").await;
    h.add_photos(&h.admin, &other, &[pending, ready]).await;
    let list = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=album"),
            None,
        )
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    let items = list.body["items"].as_array().unwrap();
    let find = |wanted: &str| items.iter().find(|item| item["id"] == wanted).unwrap();
    assert_eq!(find(&id)["photo_count"], 0);
    assert_eq!(find(&id)["cover"], Value::Null);
    assert_eq!(find(&other)["photo_count"], 2);
    assert_eq!(find(&other)["cover"]["id"], ready.to_string());
    // Other kinds carry neither.
    let news = h.create(&h.admin, "Kabar", "Isi.").await;
    let list = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=news_post"),
            None,
        )
        .await;
    let item = &list.body["items"][0];
    assert_eq!(item["id"], news["id"]);
    assert_eq!(item["photo_count"], Value::Null);
    assert_eq!(item["cover"], Value::Null);
}

#[sqlx::test]
async fn writer_cannot_change_photos_of_a_published_album(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let id = h.make_album(&writer, "Karang taruna").await;
    let (a, b) = (
        h.asset("image", "ready").await,
        h.asset("image", "ready").await,
    );
    assert_eq!(
        h.add_photos(&writer, &id, &[a, b]).await.status,
        StatusCode::OK
    );
    h.publish_album(&id).await;

    for reply in [
        h.add_photos(&writer, &id, &[a]).await,
        h.caption(&writer, &id, a, json!("x")).await,
        h.remove_photo(&writer, &id, a).await,
        h.reorder_photos(&writer, &id, &[b, a]).await,
    ] {
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
        assert_eq!(reply.code(), "content_not_editable");
    }
    assert_eq!(photo_ids(&h.get_album(&id).await), ids(&[a, b]));
    // Another Draft by someone else is not theirs either.
    let theirs = h.make_album(&h.admin, "Milik admin").await;
    let denied = h.add_photos(&writer, &theirs, &[a]).await;
    assert_eq!(denied.code(), "content_not_editable");
    // Without either content Permission nothing is allowed.
    let reader = h.user_with("pembaca", &[]).await;
    assert_eq!(
        h.add_photos(&reader, &id, &[a]).await.code(),
        "permission_denied"
    );
}

#[sqlx::test]
async fn sign_in_photos_come_from_published_albums(pool: PgPool) {
    let h = Harness::new(pool).await;
    assert_eq!(h.public(SIGN_IN).await.body, json!([]));

    // A Draft album never shows, nor does a published one without a ready photo.
    let draft = h.make_album(&h.admin, "Draf rahasia").await;
    let secret = h.asset("image", "ready").await;
    h.add_photos(&h.admin, &draft, &[secret]).await;
    assert_eq!(h.public(SIGN_IN).await.body, json!([]));

    let mut firsts = Vec::new();
    for n in 1..=6 {
        let (_, photo) = h.published_album(&format!("Album {n}")).await;
        firsts.push(photo);
    }
    let reply = h.public(SIGN_IN).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let slides = reply.body.as_array().unwrap();
    assert_eq!(slides.len(), 5);
    assert_eq!(slides[0]["caption"], "Album 6");
    assert_eq!(slides[0]["photo"]["id"], firsts[5].to_string());
    assert_eq!(slides[4]["caption"], "Album 2");
    assert!(
        slides
            .iter()
            .all(|slide| slide["photo"]["id"] != secret.to_string())
    );

    // An album whose only photos are pending is skipped, not counted.
    let id = h.make_album(&h.admin, "Menunggu").await;
    let ready = h.asset("image", "ready").await;
    h.add_photos(&h.admin, &id, &[ready]).await;
    h.publish_album(&id).await;
    sqlx::query("UPDATE media_assets SET status = 'pending' WHERE id = $1")
        .bind(ready)
        .execute(&h.pool)
        .await
        .unwrap();
    let after = h.public(SIGN_IN).await;
    assert_eq!(after.body[0]["caption"], "Album 6");
}

#[sqlx::test]
async fn photo_writes_on_a_published_album_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (a, b) = (
        h.asset("image", "ready").await,
        h.asset("image", "ready").await,
    );
    let draft = h.make_album(&h.admin, "Draf").await;
    let before = h.purge_jobs().await;
    h.add_photos(&h.admin, &draft, &[a, b]).await;
    h.caption(&h.admin, &draft, a, json!("x")).await;
    h.reorder_photos(&h.admin, &draft, &[b, a]).await;
    h.remove_photo(&h.admin, &draft, a).await;
    assert_eq!(
        h.purge_jobs().await,
        before,
        "a Draft changes nothing public"
    );

    let (id, first) = h.published_album("Terbit").await;
    let before = h.purge_jobs().await;
    h.add_photos(&h.admin, &id, &[a, b]).await;
    assert_eq!(h.purge_jobs().await, before + 1);
    h.caption(&h.admin, &id, a, json!("Satu")).await;
    assert_eq!(h.purge_jobs().await, before + 2);
    h.reorder_photos(&h.admin, &id, &[b, a, first]).await;
    assert_eq!(h.purge_jobs().await, before + 3);
    h.remove_photo(&h.admin, &id, b).await;
    assert_eq!(h.purge_jobs().await, before + 4);

    // Writes that change nothing purge nothing.
    h.add_photos(&h.admin, &id, &[a]).await;
    h.caption(&h.admin, &id, a, json!("Satu")).await;
    h.reorder_photos(&h.admin, &id, &[a, first]).await;
    assert_eq!(h.purge_jobs().await, before + 4);
}

#[sqlx::test]
async fn album_fields_are_validated_and_saved(pool: PgPool) {
    let h = Harness::new(pool).await;
    let bad = h
        .call(
            &h.admin,
            Method::POST,
            ALBUMS,
            Some(json!({"title": " ", "description": "x".repeat(501), "held_on": "kemarin"})),
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    let fields: Vec<(&str, &str)> = bad.body["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["field"].as_str().unwrap(), e["code"].as_str().unwrap()))
        .collect();
    assert!(fields.contains(&("title", "title_length")));
    assert!(fields.contains(&("description", "text_too_long")));
    assert!(fields.contains(&("held_on", "invalid")));

    let id = h.make_album(&h.admin, "Awal").await;
    let current = h.get_album(&id).await;
    assert_eq!(current["held_on"], "2026-08-17");
    let put = |title: &str, stamp: &Value, extra: Value| {
        let mut body = json!({"title": title, "description": null, "held_on": null,
                              "updated_at": stamp});
        if let Value::Object(extra) = extra {
            for (key, value) in extra {
                body[key] = value;
            }
        }
        body
    };
    let missing = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{ALBUMS}/{id}"),
            Some(json!({"title": "Awal", "updated_at": current["updated_at"]})),
        )
        .await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing.field_error(), ("description", "required"));

    let saved = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{ALBUMS}/{id}"),
            Some(put("Baru", &current["updated_at"], json!({}))),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    assert_eq!(saved.body["title"], "Baru");
    assert_eq!(saved.body["description"], Value::Null);
    assert_eq!(saved.body["held_on"], Value::Null);
    assert_ne!(saved.body["updated_at"], current["updated_at"]);

    let stale = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{ALBUMS}/{id}"),
            Some(put("Lain", &current["updated_at"], json!({}))),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "stale_write");

    let same = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{ALBUMS}/{id}"),
            Some(put("Baru", &saved.body["updated_at"], json!({}))),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(same.body["updated_at"], saved.body["updated_at"]);
    // create + one real update; the no-op recorded nothing.
    assert_eq!(h.audits(&id, None).await, 2);
}

#[sqlx::test]
async fn public_albums_are_404_before_setup(pool: PgPool) {
    let state = common::test_state(pool);
    let app = pranata::app(state);
    for uri in [PUBLIC, &format!("{PUBLIC}/x"), SIGN_IN] {
        let response = tower::ServiceExt::oneshot(
            app.clone(),
            axum::http::Request::builder()
                .uri(uri)
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[sqlx::test]
async fn the_last_ready_photo_of_a_published_album_stays(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (id, photo) = h.published_album("Terbit").await;
    let jobs = h.purge_jobs().await;
    let reply = h.remove_photo(&h.admin, &id, photo).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.code(), "album_empty");
    assert_eq!(photo_ids(&h.get_album(&id).await), ids(&[photo]));
    assert_eq!(h.purge_jobs().await, jobs);
}
