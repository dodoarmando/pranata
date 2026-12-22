mod common;
mod content_harness;

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::{FlakyStorage, RecordingStorage};
use content_harness::{CONTENT, Harness, Reply};
use http_body_util::BodyExt;
use pranata::{
    jobs::{self, Job},
    media::{LocalStorage, Storage, document_public_path},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;
use tower::ServiceExt;

const DOCUMENTS: &str = "/api/admin/transparency-documents";
const PUBLIC: &str = "/api/public/documents";
const BOUNDARY: &str = "pranata-test-boundary";

/// A minimal PDF; `tag` makes the bytes, so the SHA-256, differ.
fn pdf(tag: &str) -> Vec<u8> {
    format!("%PDF-1.4\n% {tag}\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n")
        .into_bytes()
}

fn multipart(file: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\ndocument\r\n\
         --{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"apbdes.pdf\"\r\n\
         Content-Type: application/pdf\r\n\r\n"
    )
    .into_bytes();
    body.extend(file);
    body.extend(format!("\r\n--{BOUNDARY}--\r\n").into_bytes());
    body
}

fn document(title: &str, kind: &str, year: i64, file: &str) -> Value {
    json!({
        "title": title,
        "document_type": kind,
        "fiscal_year": year,
        "description": "Dokumen resmi.",
        "file_asset_id": file,
    })
}

impl Harness {
    /// Upload a PDF as the Administrator; answers the asset id.
    async fn upload_pdf(&self, tag: &str) -> String {
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/admin/media")
            .header(header::COOKIE, &self.admin.cookie)
            .header("x-csrf-token", &self.admin.csrf)
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(Body::from(multipart(&pdf(tag))))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status, StatusCode::CREATED, "{body}");
        body["id"].as_str().unwrap().to_owned()
    }

    /// The public storage path of the PDF of `asset`.
    async fn public_path(&self, asset: &str) -> String {
        let sha: Vec<u8> = sqlx::query_scalar("SELECT sha256 FROM media_assets WHERE id = $1")
            .bind(uuid::Uuid::parse_str(asset).unwrap())
            .fetch_one(&self.pool)
            .await
            .unwrap();
        document_public_path(&pranata::media::hex(&sha))
    }

    async fn is_public(&self, asset: &str) -> bool {
        let path = self.public_path(asset).await;
        self.state.storage.get(&path).await.is_ok()
    }

    async fn add_document(&self, title: &str, kind: &str, year: i64, file: &str) -> Reply {
        self.call(
            &self.admin,
            Method::POST,
            DOCUMENTS,
            Some(document(title, kind, year, file)),
        )
        .await
    }

    async fn draft_document(&self, title: &str, kind: &str, year: i64, file: &str) -> String {
        let reply = self.add_document(title, kind, year, file).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.str("id")
    }

    async fn document(&self, id: &str) -> Value {
        let reply = self
            .call(&self.admin, Method::GET, &format!("{DOCUMENTS}/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn move_document(&self, id: &str, action: &str) -> Reply {
        let current = self.document(id).await;
        self.transition(&self.admin, id, action, &current["updated_at"])
            .await
    }

    async fn publish_document(&self, id: &str) {
        let reply = self.move_document(id, "publish").await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    async fn unpublish_document(&self, id: &str) {
        let reply = self.move_document(id, "unpublish").await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }

    /// The open withdrawal jobs of `asset`.
    async fn open_withdrawals(&self, asset: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM jobs
             WHERE kind = 'withdraw_document' AND payload->>'asset_id' = $1
               AND done_at IS NULL AND failed_at IS NULL",
        )
        .bind(asset)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Run the queued withdrawals as if their delay had passed.
    async fn run_withdrawals(&self) {
        sqlx::query("UPDATE jobs SET run_at = now() WHERE kind = 'withdraw_document'")
            .execute(&self.pool)
            .await
            .unwrap();
        while jobs::claim_and_run(&self.state).await.unwrap() {}
    }

    /// Put the public copy of `asset` back, as if the direct call after a
    /// commit never ran, and check that its queued job removes it.
    async fn assert_the_job_withdraws(&self, asset: &str) {
        assert_eq!(self.open_withdrawals(asset).await, 1);
        let path = self.public_path(asset).await;
        self.state
            .storage
            .put(&path, pdf("left behind").into())
            .await
            .unwrap();
        self.run_withdrawals().await;
        assert!(!self.is_public(asset).await, "the job withdraws the copy");
        assert_eq!(self.open_withdrawals(asset).await, 0);
    }

    async fn public_documents(&self, query: &str) -> Value {
        let reply = self.public(&format!("{PUBLIC}{query}")).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }
}

#[sqlx::test]
async fn publishing_makes_the_pdf_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h
        .draft_document("APBDes 2027", "apbdes", 2027, &asset)
        .await;
    assert!(!h.is_public(&asset).await, "a Draft publishes nothing");
    let draft = h.document(&id).await;
    assert!(draft["file"]["public_url"].is_null());
    assert_eq!(draft["file"]["original_name"], "apbdes.pdf");
    assert_eq!(draft["file"]["bytes"], pdf("a").len());

    h.publish_document(&id).await;
    let path = h.public_path(&asset).await;
    assert_eq!(
        h.state.storage.get(&path).await.unwrap().to_vec(),
        pdf("a"),
        "the public copy holds the original bytes"
    );
    let published = h.document(&id).await;
    assert_eq!(
        published["file"]["public_url"],
        format!("/media/{}", path.strip_prefix("public/").unwrap())
    );
    assert!(path.starts_with("public/") && path.contains(".pdf"));
}

#[sqlx::test]
async fn unpublishing_withdraws_the_pdf(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h
        .draft_document("APBDes 2027", "apbdes", 2027, &asset)
        .await;
    h.publish_document(&id).await;
    assert!(h.is_public(&asset).await);
    h.unpublish_document(&id).await;
    assert!(!h.is_public(&asset).await);
    assert!(h.document(&id).await["file"]["public_url"].is_null());
    // The private original stays for the next publish.
    h.publish_document(&id).await;
    assert!(h.is_public(&asset).await);
}

#[sqlx::test]
async fn shared_file_stays_while_another_document_is_published(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let first = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    let second = h
        .draft_document("Salinan APBDes", "apbdes", 2027, &asset)
        .await;
    h.publish_document(&first).await;
    h.publish_document(&second).await;
    h.unpublish_document(&first).await;
    assert!(h.is_public(&asset).await, "the second is still Published");
    h.unpublish_document(&second).await;
    assert!(!h.is_public(&asset).await);
}

#[sqlx::test]
async fn replacing_the_file_of_a_published_document_moves_the_copy(pool: PgPool) {
    let h = Harness::new(pool).await;
    let old = h.upload_pdf("old").await;
    let new = h.upload_pdf("new").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &old).await;
    h.publish_document(&id).await;
    let current = h.document(&id).await;
    let mut body = document("APBDes", "apbdes", 2027, &new);
    body["updated_at"] = current["updated_at"].clone();
    let purges = h.purge_jobs().await;
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{DOCUMENTS}/{id}"),
            Some(body),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(!h.is_public(&old).await, "the old copy is withdrawn");
    assert!(h.is_public(&new).await, "the new file is public");
    assert_eq!(reply.body["file"]["id"], new);
    assert_eq!(h.purge_jobs().await, purges + 1);
    let changes: Value = sqlx::query_scalar(
        "SELECT changes FROM audit_entries WHERE object_id = $1 AND action = 'update'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert!(changes.to_string().contains("file_asset_id"), "{changes}");
}

#[sqlx::test]
async fn editing_a_draft_never_copies_the_file(pool: PgPool) {
    let h = Harness::new(pool).await;
    let old = h.upload_pdf("old").await;
    let new = h.upload_pdf("new").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &old).await;
    let current = h.document(&id).await;
    let mut body = document("APBDes", "apbdes", 2027, &new);
    body["updated_at"] = current["updated_at"].clone();
    let purges = h.purge_jobs().await;
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{DOCUMENTS}/{id}"),
            Some(body),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert!(!h.is_public(&new).await);
    assert_eq!(h.purge_jobs().await, purges, "a Draft edit purges nothing");
}

#[sqlx::test]
async fn image_is_file_not_pdf(pool: PgPool) {
    let h = Harness::new(pool).await;
    let image = h.asset("image", "ready").await.to_string();
    let reply = h.add_document("APBDes", "apbdes", 2027, &image).await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.field_error(), ("file_asset_id", "file_not_pdf"));
    let unknown = h
        .add_document("APBDes", "apbdes", 2027, &uuid::Uuid::new_v4().to_string())
        .await;
    assert_eq!(unknown.field_error(), ("file_asset_id", "file_not_pdf"));
}

#[sqlx::test]
async fn fields_are_validated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    for year in [1999, 2101] {
        let reply = h.add_document("APBDes", "apbdes", year, &asset).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{year}");
        assert_eq!(reply.field_error(), ("fiscal_year", "year_invalid"));
    }
    let mut body = document("APBDes", "apbdes", 2027, &asset);
    body["description"] = json!("x".repeat(301));
    let long = h.call(&h.admin, Method::POST, DOCUMENTS, Some(body)).await;
    assert_eq!(long.field_error(), ("description", "text_too_long"));
    let blank = h.add_document("  ", "apbdes", 2027, &asset).await;
    assert_eq!(blank.field_error(), ("title", "title_length"));
    let kind = h.add_document("APBDes", "memo", 2027, &asset).await;
    assert_eq!(
        kind.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        kind.body
    );
    assert_eq!(kind.field_error(), ("document_type", "invalid"));
}

#[sqlx::test]
async fn writes_are_audited_and_no_ops_record_nothing(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let created = h.add_document("APBDes", "apbdes", 2027, &asset).await;
    let id = created.str("id");
    assert_eq!(h.audits(&id, Some("create")).await, 1);
    assert_eq!(created.body["status"], "draft");
    assert_eq!(created.body["can_edit"], true);

    let url = format!("{DOCUMENTS}/{id}");
    let current = h.document(&id).await;
    let body = |description: Option<Value>, year: i64| {
        let mut body = document("APBDes", "apbdes", year, &asset);
        body["updated_at"] = current["updated_at"].clone();
        match description {
            Some(value) => body["description"] = value,
            None => {
                body.as_object_mut().unwrap().remove("description");
            }
        }
        body
    };

    let missing = h
        .call(&h.admin, Method::PUT, &url, Some(body(None, 2027)))
        .await;
    assert_eq!(
        missing.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        missing.body
    );
    assert_eq!(missing.field_error(), ("description", "required"));

    let mut no_title = body(Some(json!("Dokumen resmi.")), 2027);
    no_title.as_object_mut().unwrap().remove("title");
    let reply = h.call(&h.admin, Method::PUT, &url, Some(no_title)).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{}", reply.body);
    assert_eq!(reply.code(), "invalid_json");

    let same = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(Some(json!("Dokumen resmi.")), 2027)),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["updated_at"], current["updated_at"]);
    assert_eq!(h.audits(&id, Some("update")).await, 0, "no-op: no entry");

    let changed = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(Some(Value::Null), 2026)),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(changed.body["fiscal_year"], 2026);
    assert!(changed.body["description"].is_null());
    assert_eq!(h.audits(&id, Some("update")).await, 1);
    let changes: Value = sqlx::query_scalar(
        "SELECT changes FROM audit_entries WHERE object_id = $1 AND action = 'update'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    let text = changes.to_string();
    assert!(
        text.contains("fiscal_year") && text.contains("description"),
        "{text}"
    );
    assert!(
        !text.contains("document_type") && !text.contains("title"),
        "{text}"
    );

    let stale = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(Some(Value::Null), 2025)),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.body);
    assert_eq!(stale.code(), "stale_write");
}

#[sqlx::test]
async fn writer_cannot_edit_a_published_document(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    h.publish_document(&id).await;
    let writer = h.writer().await;
    let url = format!("{DOCUMENTS}/{id}");
    let current = h.call(&writer, Method::GET, &url, None).await.body;
    let mut body = document("Lain", "apbdes", 2027, &asset);
    body["updated_at"] = current["updated_at"].clone();
    let reply = h.call(&writer, Method::PUT, &url, Some(body)).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.code(), "content_not_editable");
    assert_eq!(current["can_edit"], false);
}

#[sqlx::test]
async fn list_shows_type_year_and_size_and_filters_by_year(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    h.draft_document("APBDes 2027", "apbdes", 2027, &asset)
        .await;
    h.draft_document("RPJMDes", "rpjmdes", 2026, &asset).await;
    let all = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=transparency_document"),
            None,
        )
        .await;
    assert_eq!(all.status, StatusCode::OK, "{}", all.body);
    assert_eq!(all.body["total"], 2);
    let item = all.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["title"] == "APBDes 2027")
        .unwrap();
    assert_eq!(item["document_type"], "apbdes");
    assert_eq!(item["fiscal_year"], 2027);
    assert_eq!(item["file_bytes"], pdf("a").len());
    assert!(item["slug"].is_null());

    let year = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=transparency_document&year=2026"),
            None,
        )
        .await;
    assert_eq!(year.body["total"], 1);
    assert_eq!(year.body["items"][0]["title"], "RPJMDes");
    let bad = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=transparency_document&year=abc"),
            None,
        )
        .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.body);
    assert_eq!(bad.field_error(), ("year", "year_invalid"));
}

#[sqlx::test]
async fn public_list_filters_by_type_and_year(pool: PgPool) {
    let h = Harness::new(pool).await;
    let one = h.upload_pdf("one").await;
    let two = h.upload_pdf("two").await;
    let three = h.upload_pdf("three").await;
    let draft = h.upload_pdf("draft").await;
    let apbdes_old = h.draft_document("APBDes 2026", "apbdes", 2026, &one).await;
    let apbdes = h
        .draft_document("APBDes Desa: 2027!", "apbdes", 2027, &two)
        .await;
    let rpjm = h.draft_document("RPJMDes", "rpjmdes", 2027, &three).await;
    h.draft_document("Belum terbit", "apbdes", 2027, &draft)
        .await;
    for id in [&apbdes_old, &apbdes, &rpjm] {
        h.publish_document(id).await;
    }

    let all = h.public_documents("").await;
    assert_eq!(all["total"], 3);
    assert_eq!(all["years"], json!([2027, 2026]));
    let titles: Vec<&str> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["title"].as_str().unwrap())
        .collect();
    // Newest fiscal year first, then the newest publication first.
    assert_eq!(titles, ["RPJMDes", "APBDes Desa: 2027!", "APBDes 2026"]);
    let item = &all["items"][1];
    assert_eq!(item["document_type"], "apbdes");
    assert_eq!(item["fiscal_year"], 2027);
    assert_eq!(item["description"], "Dokumen resmi.");
    assert_eq!(item["file"]["name"], "apbdes-desa-2027.pdf");
    assert_eq!(item["file"]["bytes"], pdf("two").len());
    let path = h.public_path(&two).await;
    assert_eq!(
        item["file"]["url"],
        format!("/media/{}", path.strip_prefix("public/").unwrap())
    );
    assert!(item["published_at"].is_string());

    let by_type = h.public_documents("?type=apbdes").await;
    assert_eq!(by_type["total"], 2);
    assert_eq!(
        by_type["years"],
        json!([2027, 2026]),
        "years list the Published documents of the type"
    );
    let by_year = h.public_documents("?year=2027").await;
    assert_eq!(by_year["total"], 2);
    let both = h.public_documents("?type=rpjmdes&year=2027").await;
    assert_eq!(both["total"], 1);
    assert_eq!(both["items"][0]["title"], "RPJMDes");
    assert_eq!(
        h.public_documents("?type=rpjmdes").await["years"],
        json!([2027])
    );
    let none = h.public_documents("?type=rpjmdes&year=2026").await;
    assert_eq!(none["total"], 0);
    assert_eq!(none["items"], json!([]));

    for query in ["?type=memo", "?year=abc", "?year=1999", "?page=0"] {
        let reply = h.public(&format!("{PUBLIC}{query}")).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{query}: {}",
            reply.body
        );
    }
}

#[sqlx::test]
async fn public_list_pages_by_twenty(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    for n in 0..21 {
        let id = h
            .draft_document(&format!("Dokumen {n}"), "other", 2027, &asset)
            .await;
        h.publish_document(&id).await;
    }
    let first = h.public_documents("").await;
    assert_eq!(first["total"], 21);
    assert_eq!(first["items"].as_array().unwrap().len(), 20);
    let second = h.public_documents("?page=2").await;
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn public_documents_are_404_before_setup(pool: PgPool) {
    let app = pranata::app(common::test_state(pool));
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("{PUBLIC}?type=memo"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn deleting_a_published_document_needs_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    h.publish_document(&id).await;
    // Sign-in opened the Sudo window; let it close.
    h.clock.advance(Duration::minutes(11));
    let uri = format!("{CONTENT}/{id}");

    let refused = h.call(&h.admin, Method::DELETE, &uri, None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);
    assert_eq!(refused.code(), "sudo_required");
    assert!(
        h.is_public(&asset).await,
        "a refused delete withdraws nothing"
    );

    let sudo = h
        .call(
            &h.admin,
            Method::POST,
            "/api/auth/sudo",
            Some(json!({"password": content_harness::PASSWORD})),
        )
        .await;
    assert_eq!(sudo.status, StatusCode::NO_CONTENT, "{}", sudo.body);
    let jobs = h.purge_jobs().await;
    let deleted = h.call(&h.admin, Method::DELETE, &uri, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audits(&id, Some("delete")).await, 1);
    assert!(!h.is_public(&asset).await, "the PDF is withdrawn");
    assert_eq!(h.public_documents("").await["total"], 0);
}

#[sqlx::test]
async fn deleting_a_draft_needs_no_sudo_and_keeps_a_shared_file(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let published = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    let draft = h.draft_document("Salinan", "apbdes", 2027, &asset).await;
    h.publish_document(&published).await;
    h.clock.advance(Duration::minutes(11));
    let deleted = h
        .call(
            &h.admin,
            Method::DELETE,
            &format!("{CONTENT}/{draft}"),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert!(h.is_public(&asset).await);
}

#[sqlx::test]
async fn sweep_keeps_the_public_pdf_of_a_published_document_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    let kept = h.upload_pdf("kept").await;
    let stale = h.upload_pdf("stale").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &kept).await;
    h.publish_document(&id).await;
    // A public copy no Published document references (a withdrawal that
    // failed after its commit).
    let stale_path = h.public_path(&stale).await;
    h.state
        .storage
        .put(&stale_path, pdf("stale").into())
        .await
        .unwrap();
    let kept_path = h.public_path(&kept).await;
    // And one whose asset row does not exist at all.
    let ownerless = format!("public/ab/{}.pdf", "ab".repeat(32));
    h.state
        .storage
        .put(&ownerless, pdf("ownerless").into())
        .await
        .unwrap();
    for rel in [&kept_path, &stale_path, &ownerless] {
        let file = std::fs::File::options()
            .write(true)
            .open(h.state.config.media_dir.join(rel))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_hours(2))
            .unwrap();
    }

    let mut conn = h.pool.acquire().await.unwrap();
    jobs::enqueue(
        &mut conn,
        Job::SweepOrphanFiles,
        time::OffsetDateTime::now_utc(),
    )
    .await
    .unwrap();
    drop(conn);
    while jobs::claim_and_run(&h.state).await.unwrap() {}

    assert!(h.state.storage.get(&kept_path).await.is_ok());
    assert!(
        h.state.storage.get(&stale_path).await.is_err(),
        "the asset exists but no Published document uses it"
    );
    assert!(h.state.storage.get(&ownerless).await.is_err());
    let original = pranata::media::original_path(
        stale_path
            .rsplit('/')
            .next()
            .unwrap()
            .trim_end_matches(".pdf"),
        pranata::media::Format::Pdf,
    );
    assert!(
        h.state.storage.get(&original).await.is_ok(),
        "the private original of an existing asset stays"
    );
}

#[sqlx::test]
async fn a_role_without_content_permissions_is_403(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let outsider = h.user_with("tamu", &[]).await;
    let reply = h
        .call(
            &outsider,
            Method::POST,
            DOCUMENTS,
            Some(document("APBDes", "apbdes", 2027, &asset)),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.code(), "permission_denied");
}

/// Rebuild the app of `h` on top of `storage`; sessions live in the database,
/// so they stay signed in.
fn use_storage(h: &mut Harness, storage: std::sync::Arc<dyn Storage>) {
    h.state.storage = storage;
    h.app = pranata::app(h.state.clone());
}

fn local_storage(h: &Harness) -> LocalStorage {
    LocalStorage::new(h.state.config.media_dir.clone())
}

#[sqlx::test]
async fn failed_withdrawal_is_retried_by_a_job(pool: PgPool) {
    let mut h = Harness::new(pool).await;
    let flaky = FlakyStorage::new(local_storage(&h));
    use_storage(&mut h, flaky.clone());
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    h.publish_document(&id).await;

    flaky.fail_deletes(1);
    h.unpublish_document(&id).await;
    assert!(h.is_public(&asset).await, "the delete failed");
    assert_eq!(h.open_withdrawals(&asset).await, 1, "no second job");

    h.run_withdrawals().await;
    assert!(!h.is_public(&asset).await);
}

#[sqlx::test]
async fn unpublishing_queues_the_withdrawal_with_the_change(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    h.publish_document(&id).await;

    h.unpublish_document(&id).await;

    h.assert_the_job_withdraws(&asset).await;
}

#[sqlx::test]
async fn deleting_queues_the_withdrawal_with_the_change(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    h.publish_document(&id).await;

    let uri = format!("{CONTENT}/{id}");
    let deleted = h.call(&h.admin, Method::DELETE, &uri, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);

    h.assert_the_job_withdraws(&asset).await;
}

#[sqlx::test]
async fn replacing_the_file_queues_the_withdrawal_with_the_change(pool: PgPool) {
    let h = Harness::new(pool).await;
    let old = h.upload_pdf("old").await;
    let new = h.upload_pdf("new").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &old).await;
    h.publish_document(&id).await;

    let mut body = document("APBDes", "apbdes", 2027, &new);
    body["updated_at"] = h.document(&id).await["updated_at"].clone();
    let uri = format!("{DOCUMENTS}/{id}");
    let reply = h.call(&h.admin, Method::PUT, &uri, Some(body)).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);

    assert_eq!(h.open_withdrawals(&new).await, 0);
    h.assert_the_job_withdraws(&old).await;
}

#[sqlx::test]
async fn a_queued_withdrawal_keeps_a_republished_file(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    h.publish_document(&id).await;
    h.unpublish_document(&id).await;
    h.publish_document(&id).await;
    assert_eq!(h.open_withdrawals(&asset).await, 1);

    h.run_withdrawals().await;

    assert_eq!(h.open_withdrawals(&asset).await, 0, "the job ran");
    assert!(h.is_public(&asset).await);
}

#[sqlx::test]
async fn a_failed_publish_commit_withdraws_the_copy(pool: PgPool) {
    let mut h = Harness::new(pool).await;
    let recorder = RecordingStorage::new(local_storage(&h));
    use_storage(&mut h, recorder.clone());
    let asset = h.upload_pdf("a").await;
    let id = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    // Every audit entry written from now on fails its transaction at commit.
    sqlx::query(
        "CREATE FUNCTION fail_commit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN RAISE EXCEPTION 'marked at commit'; END $$",
    )
    .execute(&h.pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE CONSTRAINT TRIGGER fail_commit AFTER INSERT ON audit_entries
         DEFERRABLE INITIALLY DEFERRED
         FOR EACH ROW EXECUTE FUNCTION fail_commit()",
    )
    .execute(&h.pool)
    .await
    .unwrap();

    let reply = h.move_document(&id, "publish").await;

    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    let path = h.public_path(&asset).await;
    assert!(
        recorder.puts().contains(&path),
        "the copy was made before the commit"
    );
    assert!(!h.is_public(&asset).await);
}

#[sqlx::test]
async fn concurrent_publish_and_withdraw_of_a_shared_file_keep_it_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    let asset = h.upload_pdf("a").await;
    let first = h.draft_document("APBDes", "apbdes", 2027, &asset).await;
    let second = h
        .draft_document("Salinan APBDes", "apbdes", 2027, &asset)
        .await;
    h.publish_document(&first).await;

    // Hold the asset's row so the publish and the withdrawal overlap, the
    // publish first in line.
    let mut holder = h.pool.begin().await.unwrap();
    sqlx::query("SELECT id FROM media_assets FOR NO KEY UPDATE")
        .execute(&mut *holder)
        .await
        .unwrap();
    tokio::join!(
        h.publish_document(&second),
        async {
            common::wait_for_lock_waits(&h.pool, 1).await;
            h.unpublish_document(&first).await;
        },
        async {
            common::wait_for_lock_waits(&h.pool, 2).await;
            holder.commit().await.unwrap();
        }
    );

    assert!(h.is_public(&asset).await);
}
