mod common;
mod content_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use content_harness::{Harness, doc};
use http_body_util::BodyExt;
use pranata::media::document_public_path;
use serde_json::{Value, json};
use sqlx::{ConnectOptions, PgPool};
use time::{Duration, OffsetDateTime, format_description::well_known::Rfc3339};
use tower::ServiceExt;

const PUBLIC: &str = "/api/public/search";
const BOUNDARY: &str = "pranata-test-boundary";

fn pdf(tag: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {tag}\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n")
        .into_bytes()
}

fn rfc3339(at: OffsetDateTime) -> String {
    at.format(&Rfc3339).unwrap()
}

impl Harness {
    /// POST `body` to an admin collection and publish the result; answers the id.
    async fn add_published(&self, path: &str, body: Value) -> String {
        let created = self.call(&self.admin, Method::POST, path, Some(body)).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
        let id = created.str("id");
        let reply = self
            .transition(&self.admin, &id, "publish", &created.body["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        id
    }

    async fn news_published(&self, title: &str, text: &str) -> String {
        self.add_published("/api/admin/news-posts", content_harness::post(title, text))
            .await
    }

    async fn page_published(&self, title: &str, text: &str) -> String {
        self.add_published(
            "/api/admin/pages",
            json!({"title": title, "body": doc(text), "parent_menu": "profile"}),
        )
        .await
    }

    async fn announcement_published(&self, title: &str, starts_on: &str, ends_on: &str) -> String {
        self.add_published(
            "/api/admin/announcements",
            json!({"title": title, "body": doc("Isi pengumuman."),
                   "starts_on": starts_on, "ends_on": ends_on}),
        )
        .await
    }

    async fn event_published(&self, title: &str, location: &str) -> String {
        let starts_at = self.clock.now_for_test() + Duration::days(3);
        self.add_published(
            "/api/admin/events",
            json!({"title": title, "body": doc("Semua warga diundang."),
                   "category_id": null, "cover_asset_id": null, "location": location,
                   "starts_at": rfc3339(starts_at),
                   "ends_at": rfc3339(starts_at + Duration::hours(2))}),
        )
        .await
    }

    async fn document_published(&self, title: &str, tag: &str) -> String {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\ndocument\r\n\
             --{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.pdf\"\r\n\
             Content-Type: application/pdf\r\n\r\n"
        )
        .into_bytes();
        body.extend(pdf(tag));
        body.extend(format!("\r\n--{BOUNDARY}--\r\n").into_bytes());
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/admin/media")
            .header(header::COOKIE, &self.admin.cookie)
            .header("x-csrf-token", &self.admin.csrf)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(body))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let asset = serde_json::from_slice::<Value>(&bytes).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        self.add_published(
            "/api/admin/transparency-documents",
            json!({"title": title, "document_type": "apbdes", "fiscal_year": 2027,
                   "description": "Dokumen resmi.", "file_asset_id": asset}),
        )
        .await
    }

    async fn search(&self, query: &str) -> Value {
        let reply = self.public(&format!("{PUBLIC}?{query}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.body);
        reply.body
    }

    /// The titles found for `q`, best first.
    async fn found(&self, q: &str) -> Vec<String> {
        titles(&self.search(&format!("q={}", q.replace(' ', "%20"))).await)
    }
}

fn titles(result: &Value) -> Vec<String> {
    result["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| hit["title"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test]
async fn finds_by_word(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published(
        "Musyawarah desa tetapkan 18 kegiatan prioritas",
        "Warga hadir.",
    )
    .await;
    h.news_published("Jadwal posyandu", "Setiap bulan.").await;
    let result = h.search("q=musyawarah").await;
    assert_eq!(result["total"], 1);
    assert_eq!(
        titles(&result),
        ["Musyawarah desa tetapkan 18 kegiatan prioritas"]
    );
    let hit = &result["items"][0];
    assert_eq!(hit["kind"], "news_post");
    assert!(hit["slug"].is_string());
    assert!(hit["file_url"].is_null());
    assert!(hit["date"].is_string());
}

#[sqlx::test]
async fn finds_with_a_typo(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published(
        "Musyawarah desa tetapkan 18 kegiatan prioritas",
        "Warga hadir.",
    )
    .await;
    h.news_published("Posyandu melati buka setiap Selasa", "Bawa buku KIA.")
        .await;
    assert_eq!(
        h.found("musyawrah").await,
        ["Musyawarah desa tetapkan 18 kegiatan prioritas"]
    );
    assert_eq!(
        h.found("posyandu melatii").await,
        ["Posyandu melati buka setiap Selasa"]
    );
}

#[sqlx::test]
async fn ignores_accents_and_case(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published("Pelatihan UMKM", "Untuk pelaku usaha.")
        .await;
    assert_eq!(h.found("PELATIHAN").await, ["Pelatihan UMKM"]);
    assert_eq!(h.found("pélatihan").await, ["Pelatihan UMKM"]);
    h.news_published("Café desa dibuka", "Kopi lokal.").await;
    assert_eq!(h.found("cafe").await, ["Café desa dibuka"]);
}

#[sqlx::test]
async fn searches_bodies_and_documents(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published(
        "Kabar desa",
        "Gotong royong membersihkan selokan pekan depan.",
    )
    .await;
    h.document_published("RKPDes 2027", "a").await;
    let result = h.search("q=selokan").await;
    assert_eq!(titles(&result), ["Kabar desa"]);
    let excerpt = result["items"][0]["excerpt"].as_str().unwrap();
    assert!(excerpt.contains("selokan"), "{excerpt}");

    let result = h.search("q=rkpdes%202027").await;
    assert_eq!(titles(&result), ["RKPDes 2027"]);
    let hit = &result["items"][0];
    assert_eq!(hit["kind"], "transparency_document");
    assert!(hit["slug"].is_null());
    let path =
        sqlx::query_scalar::<_, Vec<u8>>("SELECT sha256 FROM media_assets WHERE kind = 'document'")
            .fetch_one(&h.pool)
            .await
            .unwrap();
    let path = document_public_path(&pranata::media::hex(&path));
    assert_eq!(
        hit["file_url"],
        format!("/media/{}", path.strip_prefix("public/").unwrap_or(&path))
    );
}

#[sqlx::test]
async fn finds_every_kind_with_its_date(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.page_published("Sejarah Lembah", "Dibuka tahun lampau.")
        .await;
    h.announcement_published("Lembah gotong royong", "2020-01-01", "2099-01-01")
        .await;
    h.event_published("Lembah bersih desa", "Lapangan").await;
    let result = h.search("q=lembah").await;
    assert_eq!(result["total"], 3);
    let mut kinds: Vec<&str> = result["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hit| hit["kind"].as_str().unwrap())
        .collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["announcement", "event", "page"]);
    for hit in result["items"].as_array().unwrap() {
        let date = hit["date"].as_str().unwrap();
        if hit["kind"] == "announcement" {
            assert_eq!(date, "2020-01-01");
        } else {
            assert_eq!(date.len(), 10, "{hit}");
        }
    }
}

#[sqlx::test]
async fn drafts_and_expired_announcements_are_not_found(pool: PgPool) {
    let h = Harness::new(pool).await;
    let draft = h
        .call(
            &h.admin,
            Method::POST,
            "/api/admin/news-posts",
            Some(content_harness::post("Rahasia draf", "Belum terbit.")),
        )
        .await;
    assert_eq!(draft.status, StatusCode::CREATED);
    h.announcement_published("Pengumuman berakhir", "2020-01-01", "2020-01-31")
        .await;
    h.announcement_published("Pengumuman berlaku", "2020-01-01", "2099-01-01")
        .await;
    h.announcement_published("Pengumuman mendatang", "2098-01-01", "2099-01-01")
        .await;
    assert_eq!(h.found("rahasia").await, Vec::<String>::new());
    assert_eq!(h.found("pengumuman").await, ["Pengumuman berlaku"]);
    // Unpublishing removes a News Post from the results.
    let id = h.news_published("Berita ditarik", "Isi.").await;
    assert_eq!(h.found("ditarik").await.len(), 1);
    h.moved(&h.admin, &id, "unpublish").await;
    assert_eq!(h.found("ditarik").await, Vec::<String>::new());
}

#[sqlx::test]
async fn kind_filter_narrows(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published("Lembah berita", "Isi.").await;
    h.page_published("Lembah profil", "Isi.").await;
    assert_eq!(h.search("q=lembah").await["total"], 2);
    let only = h.search("q=lembah&kind=page").await;
    assert_eq!(titles(&only), ["Lembah profil"]);
    assert_eq!(only["total"], 1);
}

#[sqlx::test]
async fn search_tolerates_punctuation(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published("Rapat desa", "Apbdes dibahas.").await;
    for q in ["%22apbdes", "rapat%20%26%20desa", "!!!", "o%27neil"] {
        assert_eq!(
            h.public(&format!("{PUBLIC}?q={q}")).await.status,
            StatusCode::OK,
            "{q}"
        );
    }
}

/// PostgreSQL refuses a NUL in a text, so it must never reach a query.
#[sqlx::test]
async fn a_nul_separates_words_like_a_space(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published("Rapat desa", "Apbdes dibahas.").await;
    assert_eq!(h.found("rapat%00").await, ["Rapat desa"]);
    assert_eq!(h.found("rapat%00desa").await, ["Rapat desa"]);
    let short = h.public(&format!("{PUBLIC}?q=a%00")).await;
    assert_eq!(short.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(short.field_error(), ("q", "query_length"));
}

#[sqlx::test]
async fn short_or_long_query_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    for q in ["", "a", "%20a%20", &"a".repeat(101)] {
        let reply = h.public(&format!("{PUBLIC}?q={q}")).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{q}");
        assert_eq!(reply.field_error(), ("q", "query_length"));
    }
    let missing = h.public(PUBLIC).await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing.field_error(), ("q", "query_length"));
    let kind = h.public(&format!("{PUBLIC}?q=desa&kind=album")).await;
    assert_eq!(kind.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(kind.field_error(), ("kind", "invalid"));
    assert_eq!(
        h.public(&format!("{PUBLIC}?q={}", "a".repeat(100)))
            .await
            .status,
        StatusCode::OK
    );
}

#[sqlx::test]
async fn pages_by_ten_and_validates_page(pool: PgPool) {
    let h = Harness::new(pool).await;
    for n in 0..12 {
        h.news_published(&format!("Gotong royong {n}"), "Isi.")
            .await;
    }
    let first = h.search("q=gotong").await;
    assert_eq!(first["total"], 12);
    assert_eq!(first["items"].as_array().unwrap().len(), 10);
    let second = h.search("q=gotong&page=2").await;
    assert_eq!(second["total"], 12);
    assert_eq!(second["items"].as_array().unwrap().len(), 2);
    let bad = h.public(&format!("{PUBLIC}?q=gotong&page=0")).await;
    assert_eq!(bad.field_error(), ("page", "invalid"));
}

#[sqlx::test]
async fn is_404_before_setup(pool: PgPool) {
    let state = common::test_state(pool);
    let app = pranata::app(state);
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("{PUBLIC}?q=a"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn renaming_a_category_refreshes_the_search_text(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h
        .call(
            &h.admin,
            Method::POST,
            "/api/admin/categories",
            Some(json!({"name": "Kesehatan"})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let category = created.str("id");
    let mut news = content_harness::post("Jadwal kegiatan", "Isi berita.");
    news["category_id"] = json!(category);
    h.add_published("/api/admin/news-posts", news).await;
    let starts_at = h.clock.now_for_test() + Duration::days(3);
    h.add_published(
        "/api/admin/events",
        json!({"title": "Senam pagi", "body": doc("Semua hadir."),
               "category_id": category, "cover_asset_id": null, "location": "Lapangan",
               "starts_at": rfc3339(starts_at),
               "ends_at": rfc3339(starts_at + Duration::hours(1))}),
    )
    .await;
    h.news_published("Berita lain", "Tanpa kategori itu.").await;
    assert_eq!(h.found("kesehatan").await.len(), 2);

    let renamed = h
        .call(
            &h.admin,
            Method::PATCH,
            &format!("/api/admin/categories/{category}"),
            Some(json!({"name": "Kebugaran"})),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    let mut found = h.found("kebugaran").await;
    found.sort();
    assert_eq!(found, ["Jadwal kegiatan", "Senam pagi"]);
    assert_eq!(h.found("kesehatan").await, Vec::<String>::new());
}

#[sqlx::test]
async fn app_connections_run_without_jit(pool: PgPool) {
    // The server may default to `jit = on` (before PostgreSQL 19 it did): ask
    // for it at connection start, so only the pool's own setting can win.
    let base = pool.connect_options().to_url_lossy().to_string();
    let separator = if base.contains('?') { '&' } else { '?' };
    let url = format!("{base}{separator}options=-c%20jit%3Don");
    let app_pool = pranata::db::connect(&url).await.unwrap();
    // Several connections, since every one must carry the setting.
    let mut held = Vec::new();
    for _ in 0..3 {
        let mut connection = app_pool.acquire().await.unwrap();
        let jit: String = sqlx::query_scalar("SHOW jit")
            .fetch_one(&mut *connection)
            .await
            .unwrap();
        assert_eq!(jit, "off");
        held.push(connection);
    }
    drop(held);
    app_pool.close().await;
}

/// The `WHERE` clause of `search::public`, with the parameters as literals.
/// Keep the two in step.
const SEARCH_PREDICATE: &str = "c.status = 'published'
    AND (to_tsvector('simple', pranata_unaccent(c.search_text))
             @@ websearch_to_tsquery('simple', pranata_unaccent('musyawarah'))
         OR pranata_unaccent(lower(c.title)) %> pranata_unaccent(lower('musyawarah')))";

#[sqlx::test]
async fn search_predicate_can_use_both_indexes(pool: PgPool) {
    let h = Harness::new(pool.clone()).await;
    h.news_published("Judul pertama", "Isi pertama.").await;
    let mut tx = pool.begin().await.unwrap();
    // On a nearly empty table the planner prefers the plain listing index
    // whatever the predicate looks like: give it a table worth indexing.
    sqlx::query(
        "INSERT INTO content_items (kind, title, status, author_id, first_published_at,
                                    published_at, search_text)
         SELECT 'news_post', 'Berita nomor ' || g || ' ' || md5(g::text), 'published',
                (SELECT id FROM users LIMIT 1), now(), now(), 'isi ' || g || ' ' || md5((g + 1)::text)
         FROM generate_series(1, 3000) g",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query("ANALYZE content_items")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("SELECT set_config('pg_trgm.word_similarity_threshold', '0.5', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    let plan: Value = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "EXPLAIN (FORMAT JSON) SELECT c.id FROM content_items c WHERE {SEARCH_PREDICATE}"
    )))
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let plan = plan.to_string();
    for index in ["content_items_search", "content_items_title_trgm"] {
        assert!(plan.contains(index), "{index} is not in the plan: {plan}");
    }
}

#[sqlx::test]
async fn typo_threshold_is_still_one_half(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.news_published("Musyawarah Desa Contoh", "Warga hadir.")
        .await;
    assert_eq!(h.found("musyawara").await, ["Musyawarah Desa Contoh"]);
    // word_similarity('mushawarah', title) is 0.571: above 0.5 and below
    // pg_trgm's default 0.6, so it matches only through the threshold that
    // `search::public` sets.
    assert_eq!(h.found("mushawarah").await, ["Musyawarah Desa Contoh"]);
    assert_eq!(h.found("rapat").await, Vec::<String>::new());
}
