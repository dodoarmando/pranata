mod common;

use std::{io::Cursor, path::PathBuf};

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use common::{RecordingStorage, test_state};
use http_body_util::BodyExt;
use image::{ImageBuffer, ImageEncoder, Rgb, codecs::jpeg::JpegEncoder};
use pranata::{
    ApiError, AppState, auth,
    jobs::{self, Job},
    media::{LocalStorage, pipeline},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;

const PASSWORD: &str = "correct horse battery";
const BOUNDARY: &str = "pranata-test-boundary";

fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// A plain gradient JPEG of the given width, with no metadata.
fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let image = ImageBuffer::from_fn(width, height, |x, y| {
        Rgb([(x % 251) as u8, (y % 241) as u8, 90])
    });
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&image)
        .unwrap();
    out
}

fn multipart(file_name: &str, file: &[u8], kind: Option<&str>) -> Vec<u8> {
    let mut body = Vec::new();
    if let Some(kind) = kind {
        body.extend(
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\n{kind}\r\n"
            )
            .into_bytes(),
        );
    }
    body.extend(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\nContent-Type: application/octet-stream\r\n\r\n"
        )
        .into_bytes(),
    );
    body.extend(file);
    body.extend(format!("\r\n--{BOUNDARY}--\r\n").into_bytes());
    body
}

struct Reply {
    status: StatusCode,
    #[allow(dead_code)]
    headers: HeaderMap,
    body: Value,
}

struct Harness {
    pool: PgPool,
    state: AppState,
    app: Router,
    cookie: String,
    csrf: String,
}

impl Harness {
    async fn new(pool: PgPool) -> Self {
        Self::with_state(pool, |state| state).await
    }

    async fn with_state(pool: PgPool, adjust: impl FnOnce(AppState) -> AppState) -> Self {
        let state = adjust(test_state(pool.clone()));
        let app = pranata::app(state.clone());
        let hash = auth::password::hash_password(PASSWORD).unwrap();
        let role = common::administrator_role(&pool).await;
        sqlx::query!(
            "INSERT INTO users (username, display_name, password_hash, role_id)
             VALUES ('budi', 'Budi Santoso', $1, $2)",
            hash,
            role.0
        )
        .execute(&pool)
        .await
        .unwrap();
        let login = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": "budi", "password": PASSWORD}).to_string(),
            ))
            .unwrap();
        let response = app.clone().oneshot(login).await.unwrap();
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
            state,
            app,
            cookie,
            csrf,
        }
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response = self.app.clone().oneshot(request).await.unwrap();
        let (parts, body) = response.into_parts();
        let bytes = body.collect().await.unwrap().to_bytes();
        Reply {
            status: parts.status,
            headers: parts.headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn upload_with(&self, body: Vec<u8>, signed_in: bool, csrf: Option<&str>) -> Reply {
        let mut builder = Request::builder()
            .method(Method::POST)
            .uri("/api/admin/media")
            .header(
                header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            );
        if signed_in {
            builder = builder.header(header::COOKIE, &self.cookie);
        }
        if let Some(csrf) = csrf {
            builder = builder.header("x-csrf-token", csrf);
        }
        self.send(builder.body(Body::from(body)).unwrap()).await
    }

    async fn upload(&self, name: &str, file: &[u8], kind: Option<&str>) -> Reply {
        self.upload_with(multipart(name, file, kind), true, Some(&self.csrf))
            .await
    }

    async fn get(&self, id: &str) -> Reply {
        self.send(
            Request::builder()
                .uri(format!("/api/admin/media/{id}"))
                .header(header::COOKIE, &self.cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    /// Run every due job, as the worker would.
    async fn run_jobs(&self) {
        while jobs::claim_and_run(&self.state).await.unwrap() {}
    }

    async fn stored(&self, rel: &str) -> Vec<u8> {
        self.state.storage.get(rel).await.unwrap().to_vec()
    }
}

fn hex_of(sha: &[u8]) -> String {
    pranata::media::hex(sha)
}

fn has_exif(bytes: &[u8]) -> bool {
    exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .is_ok()
}

fn widths(body: &Value) -> Vec<u64> {
    body["variants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|variant| variant["width"].as_u64().unwrap())
        .collect()
}

#[sqlx::test]
async fn gps_exif_is_stripped(pool: PgPool) {
    let raw = fixture("gps.jpg");
    assert!(has_exif(&raw), "the fixture must carry an EXIF block");
    let h = Harness::new(pool).await;

    let created = h.upload("IMG-001.jpg", &raw, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    assert_eq!(created.body["status"], "pending");
    h.run_jobs().await;

    let asset = h.get(created.body["id"].as_str().unwrap()).await;
    assert_eq!(asset.status, StatusCode::OK);
    assert_eq!(asset.body["status"], "ready");

    let row = sqlx::query!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let hex = hex_of(&row.sha256);
    let original = h
        .stored(&format!("originals/{}/{hex}.jpg", &hex[..2]))
        .await;
    assert!(!has_exif(&original), "stored original still has EXIF");
    assert!(!original.windows(6).any(|w| w == b"Exif\0\0"));
    // The original is still a JPEG.
    assert_eq!(&original[..3], &[0xFF, 0xD8, 0xFF]);

    let variants = asset.body["variants"].as_array().unwrap();
    assert_eq!(variants.len(), 1, "a 64 px image has only its own width");
    for variant in variants {
        let url = variant["url"].as_str().unwrap();
        let rel = format!("public/{}", url.strip_prefix("/media/").unwrap());
        let bytes = h.stored(&rel).await;
        assert!(!has_exif(&bytes), "{url} still has EXIF");
        assert!(
            !bytes.windows(4).any(|w| w == b"EXIF"),
            "{url} has an EXIF chunk"
        );
        assert!(
            !bytes.windows(4).any(|w| w == b"ICCP"),
            "{url} has an ICC chunk"
        );
    }
}

#[sqlx::test]
async fn orientation_6_is_applied(pool: PgPool) {
    let raw = fixture("rotated-6.jpg");
    let (raw_w, raw_h) = image::ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .unwrap()
        .into_dimensions()
        .unwrap();
    assert_eq!((raw_w, raw_h), (80, 40));
    let h = Harness::new(pool).await;

    let created = h.upload("rotated.jpg", &raw, None).await;
    assert_eq!(created.status, StatusCode::CREATED);
    h.run_jobs().await;
    let asset = h.get(created.body["id"].as_str().unwrap()).await;

    // Width and height are swapped compared with the raw header.
    assert_eq!(asset.body["width"], raw_h);
    assert_eq!(asset.body["height"], raw_w);
    let url = asset.body["variants"][0]["url"].as_str().unwrap();
    let variant = h
        .stored(&format!("public/{}", url.strip_prefix("/media/").unwrap()))
        .await;
    let (w, v_h) = image::ImageReader::new(Cursor::new(&variant))
        .with_guessed_format()
        .unwrap()
        .into_dimensions()
        .unwrap();
    assert_eq!((w, v_h), (40, 80));
}

#[sqlx::test]
async fn variants_never_upscale(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.upload("wide.jpg", &jpeg(1000, 600), None).await;
    assert_eq!(created.status, StatusCode::CREATED);
    h.run_jobs().await;
    let asset = h.get(created.body["id"].as_str().unwrap()).await;

    // 1600 and 2560 would upscale; the image's own width keeps the largest
    // public image sharp.
    assert_eq!(widths(&asset.body), [480, 960, 1000]);

    let row = sqlx::query!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let hex = hex_of(&row.sha256);
    for variant in asset.body["variants"].as_array().unwrap() {
        let width = variant["width"].as_u64().unwrap();
        assert_eq!(
            variant["url"],
            format!("/media/{}/{hex}-{width}.webp", &hex[..2])
        );
        let bytes = h
            .stored(&format!("public/{}/{hex}-{width}.webp", &hex[..2]))
            .await;
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WEBP");
    }
    // Originals are private.
    let root = h.state.config.media_dir.clone();
    assert!(
        root.join(format!("originals/{}/{hex}.jpg", &hex[..2]))
            .exists()
    );
    for entry in walk(&root.join("public")) {
        assert_eq!(entry.extension().unwrap(), "webp");
    }
}

fn walk(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[sqlx::test]
async fn large_images_get_every_width(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.upload("big.jpg", &jpeg(1700, 40), None).await;
    h.run_jobs().await;
    let asset = h.get(created.body["id"].as_str().unwrap()).await;
    assert_eq!(widths(&asset.body), [480, 960, 1600, 1700]);
}

#[sqlx::test]
async fn heic_is_415(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h.upload("IMG.heic", &fixture("fake.heic"), None).await;
    assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(reply.body["code"], "unsupported_media_type");

    // Kind and content must agree.
    let pdf = fixture("doc.pdf");
    let reply = h.upload("a.pdf", &pdf, Some("image")).await;
    assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    let reply = h.upload("a.jpg", &jpeg(50, 50), Some("document")).await;
    assert_eq!(reply.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);

    let rows = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
}

#[sqlx::test]
async fn bomb_is_rejected_before_decode(pool: PgPool) {
    let bomb = fixture("bomb.png");
    assert!(bomb.len() < 200);

    // The pipeline refuses on the header alone.
    let error = pipeline::process_image(&bomb).unwrap_err();
    assert!(
        matches!(error, ApiError::Unprocessable("image_too_large")),
        "{error:?}"
    );

    let h = Harness::new(pool).await;
    let reply = h.upload("bomb.png", &bomb, None).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["code"], "image_too_large");
    let assets = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let queued = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!((assets, queued), (0, 0));
}

#[sqlx::test]
async fn same_file_twice_returns_same_asset(pool: PgPool) {
    let h = Harness::new(pool).await;
    let file = jpeg(300, 200);
    let first = h.upload("one.jpg", &file, None).await;
    let second = h.upload("copy-of-one.jpg", &file, None).await;
    assert_eq!(first.status, StatusCode::CREATED);
    assert_eq!(second.status, StatusCode::OK);
    assert_eq!(first.body["id"], second.body["id"]);

    let assets = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let queued = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let audited = sqlx::query_scalar!(
        "SELECT count(*) AS \"n!\" FROM audit_entries WHERE object_type = 'media_asset'"
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!((assets, queued, audited), (1, 1, 1));
}

#[sqlx::test]
async fn upload_writes_audit_entry_and_job_together(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.upload("kegiatan.jpg", &jpeg(200, 100), None).await;
    let id = created.body["id"].as_str().unwrap();
    let entry = sqlx::query!(
        "SELECT action, object_type, object_id, actor FROM audit_entries
         WHERE object_type = 'media_asset'"
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(entry.action, "create");
    assert_eq!(entry.object_id, id);
    assert!(entry.actor.is_some());
    let job = sqlx::query!("SELECT kind, payload FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(job.kind, "process_image");
    assert_eq!(job.payload["asset_id"], id);
}

#[sqlx::test]
async fn oversize_upload_is_413(pool: PgPool) {
    let h = Harness::new(pool).await;
    // Images stop at 10 MB.
    let mut image = vec![0xFF, 0xD8, 0xFF];
    image.resize(10 * 1024 * 1024 + 1, 0);
    let reply = h.upload("huge.jpg", &image, None).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(reply.body["code"], "file_too_large");

    // PDFs stop at 20 MB.
    let mut pdf = b"%PDF-1.4\n".to_vec();
    pdf.resize(20 * 1024 * 1024 + 1, b' ');
    let reply = h.upload("huge.pdf", &pdf, Some("document")).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(reply.body["code"], "file_too_large");

    // Far beyond any limit, the request body limit answers the same way.
    let mut huge = vec![0xFF, 0xD8, 0xFF];
    huge.resize(25 * 1024 * 1024, 0);
    let reply = h.upload("huge.jpg", &huge, None).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(reply.body["code"], "file_too_large");
}

#[sqlx::test]
async fn documents_are_ready_at_once_and_get_no_job(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h
        .upload("laporan.pdf", &fixture("doc.pdf"), Some("document"))
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.body["kind"], "document");
    assert_eq!(reply.body["status"], "ready");
    assert_eq!(reply.body["variants"], json!([]));
    let queued = sqlx::query_scalar!("SELECT count(*) AS \"n!\" FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(queued, 0);
}

#[sqlx::test]
async fn undecodable_image_is_marked_failed_without_retries(pool: PgPool) {
    let h = Harness::new(pool).await;
    // The header is intact, the pixel data is cut off.
    let image = ImageBuffer::from_fn(300, 200, |x, y| {
        Rgb([(x * y % 251) as u8, 7, (x % 13) as u8])
    });
    let mut file = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut file), image::ImageFormat::Png)
        .unwrap();
    file.truncate(file.len() / 2);
    let created = h.upload("cut.png", &file, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    h.run_jobs().await;
    let asset = h.get(created.body["id"].as_str().unwrap()).await;
    assert_eq!(asset.body["status"], "failed");
    let job = sqlx::query!("SELECT done_at, attempts FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert!(job.done_at.is_some());
    assert_eq!(job.attempts, 1, "one attempt, no retries");
}

#[sqlx::test]
async fn media_routes_need_a_session_and_csrf(pool: PgPool) {
    let h = Harness::new(pool).await;
    let body = multipart("a.jpg", &jpeg(50, 50), None);

    let anonymous = h.upload_with(body.clone(), false, None).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);

    let no_csrf = h.upload_with(body.clone(), true, None).await;
    assert_eq!(no_csrf.status, StatusCode::FORBIDDEN);
    assert_eq!(no_csrf.body["code"], "csrf_mismatch");

    let read = h
        .send(
            Request::builder()
                .uri(format!("/api/admin/media/{}", uuid::Uuid::new_v4()))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(read.status, StatusCode::UNAUTHORIZED);

    let missing = h.get(&uuid::Uuid::new_v4().to_string()).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.body["code"], "media_not_found");
    let malformed = h.get("not-a-uuid").await;
    assert_eq!(malformed.status, StatusCode::NOT_FOUND);
    assert_eq!(malformed.body["code"], "media_not_found");
}

#[sqlx::test]
async fn upload_needs_a_file_field(pool: PgPool) {
    let h = Harness::new(pool).await;
    let body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"kind\"\r\n\r\nimage\r\n--{BOUNDARY}--\r\n"
    )
    .into_bytes();
    let reply = h.upload_with(body, true, Some(&h.csrf)).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.body["errors"][0]["field"], "file");
}

/// Upload an image, lose its stored original, and run its job until it gives up.
async fn exhaust_job(h: &Harness, file: &[u8]) -> Value {
    let created = h.upload("kegiatan.jpg", file, None).await;
    assert_eq!(created.status, StatusCode::CREATED);
    let row = sqlx::query!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let hex = hex_of(&row.sha256);
    std::fs::remove_file(
        h.state
            .config
            .media_dir
            .join(format!("originals/{}/{hex}.jpg", &hex[..2])),
    )
    .unwrap();
    for _ in 0..jobs::MAX_ATTEMPTS {
        sqlx::query!("UPDATE jobs SET run_at = now()")
            .execute(&h.pool)
            .await
            .unwrap();
        assert!(jobs::claim_and_run(&h.state).await.unwrap());
    }
    created.body
}

#[sqlx::test]
async fn exhausted_job_marks_asset_failed(pool: PgPool) {
    let h = Harness::new(pool).await;
    let body = exhaust_job(&h, &jpeg(300, 200)).await;
    let job = sqlx::query!("SELECT failed_at FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert!(job.failed_at.is_some());
    let asset = h.get(body["id"].as_str().unwrap()).await;
    assert_eq!(asset.body["status"], "failed");
}

#[sqlx::test]
async fn reupload_of_failed_asset_retries(pool: PgPool) {
    let h = Harness::new(pool).await;
    let file = jpeg(300, 200);
    let body = exhaust_job(&h, &file).await;

    let again = h.upload("kegiatan.jpg", &file, None).await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["id"], body["id"]);
    assert_eq!(again.body["status"], "pending");
    let open = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM jobs WHERE done_at IS NULL AND failed_at IS NULL"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(open, 1, "a fresh job is queued");

    h.run_jobs().await;
    let asset = h.get(body["id"].as_str().unwrap()).await;
    assert_eq!(asset.body["status"], "ready");
    let assets = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM media_assets"#)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(assets, 1);
}

#[sqlx::test]
async fn rejected_image_leaves_no_original_behind(pool: PgPool) {
    let h = Harness::new(pool).await;
    // A raw upload that carries GPS must not stay on disk once it is rejected.
    let mut file = jpeg(400, 300);
    file.truncate(file.len() / 3);
    let created = h.upload("cut.jpg", &file, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let sha = sqlx::query_scalar!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let key = pranata::media::original_path(&hex_of(&sha), pranata::media::Format::Jpeg);
    assert!(
        h.state.storage.get(&key).await.is_ok(),
        "stored before the job"
    );
    h.run_jobs().await;
    let asset = h.get(created.body["id"].as_str().unwrap()).await;
    assert_eq!(asset.body["status"], "failed");
    assert!(
        h.state.storage.get(&key).await.is_err(),
        "the rejected original must be deleted"
    );
}

#[sqlx::test]
async fn truncated_jpeg_is_failed(pool: PgPool) {
    let h = Harness::new(pool).await;
    // A photo cut off by a dropped connection: the header and the first part
    // of the pixel data arrived, the end-of-image marker did not.
    let mut file = jpeg(400, 300);
    file.truncate(file.len() / 3);
    let created = h.upload("cut.jpg", &file, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    h.run_jobs().await;
    let asset = h.get(created.body["id"].as_str().unwrap()).await;
    assert_eq!(asset.body["status"], "failed");
    assert_eq!(asset.body["variants"], json!([]));

    let error = pipeline::process_image(&file).unwrap_err();
    assert!(
        matches!(error, ApiError::Unprocessable("image_truncated")),
        "{error:?}"
    );
}

#[sqlx::test]
async fn concurrent_duplicate_uploads_create_one_asset(pool: PgPool) {
    let h = Harness::new(pool).await;
    let file = jpeg(300, 200);
    let (a, b) = tokio::join!(
        h.upload("a.jpg", &file, None),
        h.upload("b.jpg", &file, None)
    );
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CREATED]);
    assert_eq!(a.body["id"], b.body["id"]);
    let assets = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM media_assets"#)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let queued = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM jobs"#)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!((assets, queued), (1, 1));
}

const SECRET: &[u8] = b"SECRET-META-7731";

/// Every marker that would show metadata survived.
fn assert_no_metadata(label: &str, bytes: &[u8]) {
    for marker in [
        &b"tEXt"[..],
        b"zTXt",
        b"iTXt",
        b"eXIf",
        b"EXIF",
        b"XMP ",
        b"ICCP",
        b"Exif\0\0",
        b"http://ns.adobe.com/xap",
        SECRET,
    ] {
        assert!(
            !bytes.windows(marker.len()).any(|w| w == marker),
            "{label} still contains {}",
            String::from_utf8_lossy(marker)
        );
    }
    assert!(!has_exif(bytes), "{label} still parses as having EXIF");
}

fn png_chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(&kind);
    crc.update(data);
    let mut out = u32::try_from(data.len()).unwrap().to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(data);
    out.extend(crc.sum().to_be_bytes());
    out
}

fn riff_chunk(kind: [u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = kind.to_vec();
    out.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
    out.extend(data);
    if data.len() % 2 == 1 {
        out.push(0);
    }
    out
}

/// A PNG carrying text and EXIF chunks.
fn png_with_metadata() -> Vec<u8> {
    let image = ImageBuffer::from_fn(120, 80, |x, y| {
        Rgb([(x * 2 % 251) as u8, (y * 3 % 241) as u8, 50])
    });
    let mut plain = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut plain), image::ImageFormat::Png)
        .unwrap();
    let split = 8 + 25; // signature and the IHDR chunk
    let mut out = plain[..split].to_vec();
    out.extend(png_chunk(
        *b"tEXt",
        &[b"Comment\0".as_slice(), SECRET].concat(),
    ));
    out.extend(png_chunk(
        *b"eXIf",
        &[b"MM\0*\0\0\0\x08".as_slice(), SECRET].concat(),
    ));
    out.extend(&plain[split..]);
    out
}

/// A lossy WebP in the extended format with EXIF and XMP chunks.
fn webp_with_metadata() -> Vec<u8> {
    let (w, h) = (96_u32, 64_u32);
    let pixels: Vec<u8> = (0..w * h * 3).map(|i| (i % 255) as u8).collect();
    let plain = webp::Encoder::from_rgb(&pixels, w, h)
        .encode_simple(false, 80.0)
        .unwrap()
        .to_vec();
    let mut vp8x = vec![0x08 | 0x04, 0, 0, 0]; // EXIF and XMP flags
    vp8x.extend(&(w - 1).to_le_bytes()[..3]);
    vp8x.extend(&(h - 1).to_le_bytes()[..3]);
    let mut body = b"WEBP".to_vec();
    body.extend(riff_chunk(*b"VP8X", &vp8x));
    body.extend(&plain[12..]); // the image chunk
    body.extend(riff_chunk(
        *b"EXIF",
        &[b"MM\0*\0\0\0\x08".as_slice(), SECRET].concat(),
    ));
    body.extend(riff_chunk(
        *b"XMP ",
        &[b"http://ns.adobe.com/xap/1.0/\0".as_slice(), SECRET].concat(),
    ));
    let mut out = b"RIFF".to_vec();
    out.extend(u32::try_from(body.len()).unwrap().to_le_bytes());
    out.extend(body);
    out
}

/// A JPEG with an XMP packet that names a secret.
fn jpeg_with_xmp() -> Vec<u8> {
    let plain = jpeg(120, 80);
    let mut payload = b"http://ns.adobe.com/xap/1.0/\0<x:xmpmeta>".to_vec();
    payload.extend(SECRET);
    payload.extend(b"</x:xmpmeta>");
    let mut out = plain[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(u16::try_from(payload.len() + 2).unwrap().to_be_bytes());
    out.extend(payload);
    out.extend(&plain[2..]);
    out
}

#[sqlx::test]
async fn no_metadata_survives_in_any_format(pool: PgPool) {
    let h = Harness::new(pool).await;
    let cases = [
        ("tagged.png", png_with_metadata(), "png"),
        ("tagged.webp", webp_with_metadata(), "webp"),
        ("tagged.jpg", jpeg_with_xmp(), "jpg"),
        ("gps.jpg", fixture("gps.jpg"), "jpg"),
    ];
    for (name, raw, ext) in cases {
        assert!(
            raw.windows(SECRET.len()).any(|w| w == SECRET) || name == "gps.jpg",
            "{name}: the input must carry the marker"
        );
        let created = h.upload(name, &raw, None).await;
        assert_eq!(
            created.status,
            StatusCode::CREATED,
            "{name}: {}",
            created.body
        );
        h.run_jobs().await;
        let asset = h.get(created.body["id"].as_str().unwrap()).await;
        assert_eq!(asset.body["status"], "ready", "{name}");

        let row = sqlx::query!(
            "SELECT sha256 FROM media_assets WHERE id = $1",
            created.body["id"]
                .as_str()
                .unwrap()
                .parse::<uuid::Uuid>()
                .unwrap()
        )
        .fetch_one(&h.pool)
        .await
        .unwrap();
        let hex = hex_of(&row.sha256);
        let original = h
            .stored(&format!("originals/{}/{hex}.{ext}", &hex[..2]))
            .await;
        assert_no_metadata(&format!("{name} original"), &original);
        let variants = asset.body["variants"].as_array().unwrap();
        assert!(!variants.is_empty(), "{name}");
        for variant in variants {
            let url = variant["url"].as_str().unwrap();
            let bytes = h
                .stored(&format!("public/{}", url.strip_prefix("/media/").unwrap()))
                .await;
            assert_no_metadata(&format!("{name} {url}"), &bytes);
        }
    }
}

#[sqlx::test]
async fn crash_looping_job_fails_after_max_attempts(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.upload("kegiatan.jpg", &jpeg(300, 200), None).await;
    assert_eq!(created.status, StatusCode::CREATED);

    // Eight workers claim the job and die before completing anything.
    for expected in 1..=jobs::MAX_ATTEMPTS {
        let mut tx = h.pool.begin().await.unwrap();
        let claimed = jobs::claim(&mut tx).await.unwrap().expect("a claim");
        tx.commit().await.unwrap();
        assert_eq!(claimed.attempts, expected);
        sqlx::query!("UPDATE jobs SET locked_until = now() - interval '1 second'")
            .execute(&h.pool)
            .await
            .unwrap();
    }

    // The ninth claim must not run the job; it gives up instead.
    let mut tx = h.pool.begin().await.unwrap();
    assert!(jobs::claim(&mut tx).await.unwrap().is_none());
    tx.commit().await.unwrap();

    let job = sqlx::query!("SELECT attempts, failed_at, last_error, locked_until FROM jobs")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(job.attempts, jobs::MAX_ATTEMPTS, "no ninth run was counted");
    assert!(job.failed_at.is_some());
    assert!(job.last_error.unwrap().contains("lease expired"));
    assert!(job.locked_until.is_none());
    let asset = h.get(created.body["id"].as_str().unwrap()).await;
    assert_eq!(asset.body["status"], "failed");
    assert!(!jobs::claim_and_run(&h.state).await.unwrap());
}

#[sqlx::test]
async fn rolled_back_upload_leaves_no_file(pool: PgPool) {
    let recorder = std::sync::OnceLock::new();
    let h = Harness::with_state(pool, |mut state| {
        let local = LocalStorage::new(state.config.media_dir.clone());
        let storage = RecordingStorage::new(local);
        recorder.set(storage.clone()).ok();
        state.storage = storage;
        state
    })
    .await;
    // Fails the audit insert of the marked upload, after its file is written.
    sqlx::query!(
        "CREATE FUNCTION fail_marked_audit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF NEW.summary LIKE '%explode%' THEN RAISE EXCEPTION 'marked'; END IF;
             RETURN NEW;
         END $$",
    )
    .execute(&h.pool)
    .await
    .unwrap();
    sqlx::query!(
        "CREATE TRIGGER fail_marked_audit BEFORE INSERT ON audit_entries
         FOR EACH ROW EXECUTE FUNCTION fail_marked_audit()",
    )
    .execute(&h.pool)
    .await
    .unwrap();

    let file = jpeg(120, 90);
    let reply = h.upload("explode.jpg", &file, None).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);

    let recorder = recorder.get().unwrap();
    let written = recorder.puts();
    assert_eq!(
        written.len(),
        1,
        "the original was written first: {written:?}"
    );
    assert!(
        h.state.storage.get(&written[0]).await.is_err(),
        "the rolled-back upload must not leave {}",
        written[0]
    );
    let assets = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM media_assets"#)
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(assets, 0);
}

/// Fails the transaction of an audit entry marked "explode" only when it
/// commits, so the upload's original is written and nothing fails before.
async fn fail_marked_audit_at_commit(pool: &PgPool) {
    sqlx::query(
        "CREATE FUNCTION fail_marked_commit() RETURNS trigger LANGUAGE plpgsql AS $$
         BEGIN
             IF NEW.summary LIKE '%explode%' THEN RAISE EXCEPTION 'marked at commit'; END IF;
             RETURN NEW;
         END $$",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "CREATE CONSTRAINT TRIGGER fail_marked_commit AFTER INSERT ON audit_entries
         DEFERRABLE INITIALLY DEFERRED
         FOR EACH ROW EXECUTE FUNCTION fail_marked_commit()",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test]
async fn commit_error_keeps_the_original(pool: PgPool) {
    let recorder = std::sync::OnceLock::new();
    let h = Harness::with_state(pool, |mut state| {
        let local = LocalStorage::new(state.config.media_dir.clone());
        let storage = RecordingStorage::new(local);
        recorder.set(storage.clone()).ok();
        state.storage = storage;
        state
    })
    .await;
    fail_marked_audit_at_commit(&h.pool).await;

    let reply = h.upload("explode.jpg", &jpeg(120, 90), None).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);

    // The commit failed here, but a commit error can also mean the database
    // committed; the original must stay for that case.
    let written = recorder.get().unwrap().puts();
    assert_eq!(written.len(), 1, "{written:?}");
    assert!(
        h.state.storage.get(&written[0]).await.is_ok(),
        "a commit error must keep {}",
        written[0]
    );
}

#[sqlx::test]
async fn commit_error_of_a_retry_keeps_the_original(pool: PgPool) {
    let recorder = std::sync::OnceLock::new();
    let h = Harness::with_state(pool, |mut state| {
        let local = LocalStorage::new(state.config.media_dir.clone());
        let storage = RecordingStorage::new(local);
        recorder.set(storage.clone()).ok();
        state.storage = storage;
        state
    })
    .await;
    let file = jpeg(120, 90);
    let first = h.upload("explode.jpg", &file, None).await;
    assert_eq!(first.status, StatusCode::CREATED, "{}", first.body);
    sqlx::query("UPDATE media_assets SET status = 'failed'")
        .execute(&h.pool)
        .await
        .unwrap();
    fail_marked_audit_at_commit(&h.pool).await;
    let recorder = recorder.get().unwrap();
    let before = recorder.puts().len();

    let reply = h.upload("explode.jpg", &file, None).await;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);

    let written = recorder.puts();
    assert_eq!(written.len(), before + 1, "{written:?}");
    let rewritten = written.last().unwrap();
    assert!(
        h.state.storage.get(rewritten).await.is_ok(),
        "a commit error must keep {rewritten}"
    );
}

fn age_file(h: &Harness, rel: &str, age: std::time::Duration) {
    let path = h.state.config.media_dir.join(rel);
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(std::time::SystemTime::now() - age)
        .unwrap();
}

#[sqlx::test]
async fn sweep_removes_orphans_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    let owned = h.upload("owned.jpg", &jpeg(100, 80), None).await;
    assert_eq!(owned.status, StatusCode::CREATED);
    h.run_jobs().await;
    let sha = sqlx::query_scalar!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let owned_original = pranata::media::original_path(&hex_of(&sha), pranata::media::Format::Jpeg);
    let owned_variant = pranata::media::variant_path(&hex_of(&sha), 100);

    let old_orphan = format!("originals/ab/{}.jpg", "ab".repeat(32));
    let old_variant = format!("public/cd/{}-480.webp", "cd".repeat(32));
    let fresh_orphan = format!("originals/ef/{}.png", "ef".repeat(32));
    for rel in [&old_orphan, &old_variant, &fresh_orphan] {
        h.state
            .storage
            .put(rel, bytes::Bytes::from_static(b"x"))
            .await
            .unwrap();
    }
    let two_hours = std::time::Duration::from_hours(2);
    for rel in [&old_orphan, &old_variant, &owned_original, &owned_variant] {
        age_file(&h, rel, two_hours);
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
    h.run_jobs().await;

    assert!(h.state.storage.get(&old_orphan).await.is_err());
    assert!(h.state.storage.get(&old_variant).await.is_err());
    assert!(
        h.state.storage.get(&fresh_orphan).await.is_ok(),
        "too young to sweep"
    );
    assert!(h.state.storage.get(&owned_original).await.is_ok());
    assert!(h.state.storage.get(&owned_variant).await.is_ok());

    let next = sqlx::query_scalar!(
        r#"SELECT EXTRACT(EPOCH FROM (run_at - now()))::float8 AS "secs!" FROM jobs
           WHERE kind = 'sweep_orphan_files' AND done_at IS NULL"#
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert!((next - 86_400.0).abs() < 60.0, "next sweep in {next} s");
}

#[sqlx::test]
async fn sweep_removes_old_temp_files_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    let name = || format!(".{}.tmp", uuid::Uuid::new_v4());
    let left_behind = [
        format!("originals/ab/{}", name()),
        format!("public/cd/{}", name()),
    ];
    let fresh = format!("originals/ab/{}", name());
    let not_ours = "originals/ab/.notes.tmp".to_owned();
    for rel in left_behind.iter().chain([&fresh, &not_ours]) {
        h.state
            .storage
            .put(rel, bytes::Bytes::from_static(b"x"))
            .await
            .unwrap();
    }
    for rel in left_behind.iter().chain([&not_ours]) {
        age_file(&h, rel, std::time::Duration::from_hours(2));
    }

    pranata::media::sweep_orphans(&h.state).await.unwrap();

    for rel in &left_behind {
        assert!(h.state.storage.get(rel).await.is_err(), "{rel}");
    }
    assert!(
        h.state.storage.get(&fresh).await.is_ok(),
        "an upload may be writing it right now"
    );
    assert!(h.state.storage.get(&not_ours).await.is_ok());
}

/// Storage that, at the sweep's re-check of a candidate, lets an identical upload land: the
/// file is rewritten and an asset row owns its hex, as it happens when an
/// upload runs between the sweep's listing and its deletion. It fires once, on the first
/// modified-time lookup.
struct UploadsAfterListing {
    inner: LocalStorage,
    pool: PgPool,
    rel: String,
    hex: String,
    insert_owner: bool,
    rewrite: bool,
    fired: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl pranata::media::Storage for UploadsAfterListing {
    async fn put(&self, rel: &str, bytes: bytes::Bytes) -> anyhow::Result<()> {
        self.inner.put(rel, bytes).await
    }

    async fn get(&self, rel: &str) -> anyhow::Result<bytes::Bytes> {
        self.inner.get(rel).await
    }

    async fn delete(&self, rel: &str) -> anyhow::Result<()> {
        self.inner.delete(rel).await
    }

    async fn list(&self, prefix: &str) -> anyhow::Result<Vec<pranata::media::StoredFile>> {
        self.inner.list(prefix).await
    }

    async fn modified(&self, rel: &str) -> anyhow::Result<Option<time::OffsetDateTime>> {
        if !self.fired.swap(true, std::sync::atomic::Ordering::SeqCst) {
            if self.insert_owner {
                sqlx::query(
                    "INSERT INTO media_assets (sha256, kind, mime, original_name, bytes, status, created_by)
                     SELECT decode($1, 'hex'), 'image', 'image/jpeg', 'again.jpg', 1, 'pending', id
                     FROM users LIMIT 1",
                )
                .bind(&self.hex)
                .execute(&self.pool)
                .await?;
            }
            if self.rewrite {
                self.inner
                    .put(&self.rel, bytes::Bytes::from_static(b"x"))
                    .await?;
            }
        }
        self.inner.modified(rel).await
    }
}

async fn sweep_with_late_upload(
    pool: PgPool,
    insert_owner: bool,
    rewrite: bool,
) -> (Harness, String) {
    let hex = "ab".repeat(32);
    let rel = format!("originals/ab/{hex}.jpg");
    let h = Harness::with_state(pool.clone(), |mut state| {
        let inner = LocalStorage::new(state.config.media_dir.clone());
        state.storage = std::sync::Arc::new(UploadsAfterListing {
            inner,
            pool,
            rel: rel.clone(),
            hex: hex.clone(),
            insert_owner,
            rewrite,
            fired: std::sync::atomic::AtomicBool::new(false),
        });
        state
    })
    .await;
    h.state
        .storage
        .put(&rel, bytes::Bytes::from_static(b"x"))
        .await
        .unwrap();
    age_file(&h, &rel, std::time::Duration::from_hours(2));
    pranata::media::sweep_orphans(&h.state).await.unwrap();
    (h, rel)
}

#[sqlx::test]
async fn sweep_keeps_a_file_that_gained_an_owner_after_the_listing(pool: PgPool) {
    let (h, rel) = sweep_with_late_upload(pool, true, false).await;
    assert!(h.state.storage.get(&rel).await.is_ok(), "owned by now");
}

#[sqlx::test]
async fn sweep_keeps_a_file_rewritten_after_the_listing(pool: PgPool) {
    let (h, rel) = sweep_with_late_upload(pool, false, true).await;
    assert!(h.state.storage.get(&rel).await.is_ok(), "fresh by now");
}

#[sqlx::test]
async fn sweep_still_deletes_an_untouched_orphan(pool: PgPool) {
    let (h, rel) = sweep_with_late_upload(pool, false, false).await;
    assert!(h.state.storage.get(&rel).await.is_err());
}

fn centre_pixel(bytes: &[u8]) -> [u8; 3] {
    let image = image::load_from_memory(bytes).unwrap().to_rgb8();
    image.get_pixel(image.width() / 2, image.height() / 2).0
}

#[sqlx::test]
async fn display_p3_photo_is_converted_to_srgb(pool: PgPool) {
    use moxcms::{ColorProfile, Layout, TransformOptions};

    let raw = fixture("p3-photo.jpg");
    // The colour as the file stores it, which Display P3 reads differently
    // from sRGB.
    let unconverted = centre_pixel(&raw);
    let mut expected = [0_u8; 3];
    ColorProfile::new_display_p3()
        .create_transform_8bit(
            Layout::Rgb,
            &ColorProfile::new_srgb(),
            Layout::Rgb,
            TransformOptions::default(),
        )
        .unwrap()
        .transform(&unconverted, &mut expected)
        .unwrap();

    let h = Harness::new(pool).await;
    let created = h.upload("p3.jpg", &raw, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    h.run_jobs().await;
    let sha = sqlx::query_scalar!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let stored = h
        .stored(&pranata::media::original_path(
            &hex_of(&sha),
            pranata::media::Format::Jpeg,
        ))
        .await;

    let got = centre_pixel(&stored);
    for channel in 0..3 {
        assert!(
            got[channel].abs_diff(expected[channel]) <= 2,
            "channel {channel}: got {got:?}, expected {expected:?}"
        );
    }
    assert!(
        (0..3).any(|c| got[c].abs_diff(unconverted[c]) >= 5),
        "the pixels were left unconverted: {got:?} vs {unconverted:?}"
    );
}

/// A solid JPEG carrying `profile`.
fn jpeg_with_profile(profile: &moxcms::ColorProfile) -> Vec<u8> {
    let image = ImageBuffer::from_pixel(64, 64, Rgb([128_u8, 90, 60]));
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, 95);
    encoder.set_icc_profile(profile.encode().unwrap()).unwrap();
    encoder.encode_image(&image).unwrap();
    out
}

/// Upload `raw`, process it, and return the centre pixel of the stored original.
async fn stored_centre_pixel(pool: PgPool, raw: &[u8]) -> [u8; 3] {
    let h = Harness::new(pool).await;
    let created = h.upload("colour.jpg", raw, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    h.run_jobs().await;
    let sha = sqlx::query_scalar!("SELECT sha256 FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    let stored = h
        .stored(&pranata::media::original_path(
            &hex_of(&sha),
            pranata::media::Format::Jpeg,
        ))
        .await;
    centre_pixel(&stored)
}

#[sqlx::test]
async fn srgb_primaries_with_another_curve_are_converted(pool: PgPool) {
    use moxcms::{ColorProfile, Layout, TransformOptions, curve_from_gamma};

    // sRGB's colorants with a gamma 1.8 curve. The `cicp` tag goes, because
    // it would override the curves.
    let mut profile = ColorProfile::new_srgb();
    profile.cicp = None;
    profile.red_trc = Some(curve_from_gamma(1.8));
    profile.green_trc = Some(curve_from_gamma(1.8));
    profile.blue_trc = Some(curve_from_gamma(1.8));
    let raw = jpeg_with_profile(&profile);
    let unconverted = centre_pixel(&raw);
    let mut expected = [0_u8; 3];
    profile
        .create_transform_8bit(
            Layout::Rgb,
            &ColorProfile::new_srgb(),
            Layout::Rgb,
            TransformOptions::default(),
        )
        .unwrap()
        .transform(&unconverted, &mut expected)
        .unwrap();

    let got = stored_centre_pixel(pool, &raw).await;

    for channel in 0..3 {
        assert!(
            got[channel].abs_diff(expected[channel]) <= 2,
            "channel {channel}: got {got:?}, expected {expected:?}"
        );
    }
    assert!(
        (0..3).any(|c| got[c].abs_diff(unconverted[c]) >= 5),
        "the pixels were left unconverted: {got:?} vs {unconverted:?}"
    );
}

#[sqlx::test]
async fn srgb_photo_keeps_its_pixels(pool: PgPool) {
    let raw = jpeg_with_profile(&moxcms::ColorProfile::new_srgb());
    let unconverted = centre_pixel(&raw);

    let got = stored_centre_pixel(pool, &raw).await;

    for channel in 0..3 {
        assert!(
            got[channel].abs_diff(unconverted[channel]) <= 2,
            "channel {channel}: got {got:?}, uploaded {unconverted:?}"
        );
    }
}

/// Storage that marks every asset `failed` the first time an original is
/// read, as if an admin action or a lease takeover landed while the job ran.
struct FailsOnRead {
    inner: LocalStorage,
    pool: PgPool,
}

#[async_trait::async_trait]
impl pranata::media::Storage for FailsOnRead {
    async fn put(&self, rel: &str, bytes: bytes::Bytes) -> anyhow::Result<()> {
        self.inner.put(rel, bytes).await
    }

    async fn get(&self, rel: &str) -> anyhow::Result<bytes::Bytes> {
        let read = self.inner.get(rel).await;
        sqlx::query!("UPDATE media_assets SET status = 'failed'")
            .execute(&self.pool)
            .await?;
        read
    }

    async fn delete(&self, rel: &str) -> anyhow::Result<()> {
        self.inner.delete(rel).await
    }

    async fn modified(&self, rel: &str) -> anyhow::Result<Option<time::OffsetDateTime>> {
        self.inner.modified(rel).await
    }

    async fn list(&self, prefix: &str) -> anyhow::Result<Vec<pranata::media::StoredFile>> {
        self.inner.list(prefix).await
    }
}

#[sqlx::test]
async fn ready_update_needs_pending(pool: PgPool) {
    let h = Harness::with_state(pool.clone(), |mut state| {
        state.storage = std::sync::Arc::new(FailsOnRead {
            inner: LocalStorage::new(state.config.media_dir.clone()),
            pool,
        });
        state
    })
    .await;
    let created = h.upload("race.jpg", &jpeg(300, 200), None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let id: uuid::Uuid = created.body["id"].as_str().unwrap().parse().unwrap();

    pranata::media::process_asset(&h.state, id).await.unwrap();

    let asset = h.get(&id.to_string()).await;
    assert_eq!(asset.body["status"], "failed");
    assert_eq!(
        asset.body["variants"],
        json!([]),
        "a failed asset has no variants"
    );
}

/// Upload an image and fail its job until it gives up, as a transient error
/// would (full disk, storage down): the raw upload stays behind. Answers the
/// uploaded bytes and the storage path of the original.
async fn fail_for_good(h: &Harness) -> (Vec<u8>, String) {
    let file = jpeg(300, 200);
    let created = h.upload("kegiatan.jpg", &file, None).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    for _ in 0..jobs::MAX_ATTEMPTS {
        sqlx::query!("UPDATE jobs SET run_at = now()")
            .execute(&h.pool)
            .await
            .unwrap();
        assert!(
            jobs::claim_and_run_with(&h.state, |_state, _job| async {
                Err(anyhow::anyhow!("disk full"))
            })
            .await
            .unwrap()
        );
    }
    let asset = sqlx::query!("SELECT sha256, status FROM media_assets")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(asset.status, "failed");
    let key = pranata::media::original_path(&hex_of(&asset.sha256), pranata::media::Format::Jpeg);
    (file, key)
}

const PAST_GRACE: std::time::Duration = std::time::Duration::from_hours(2);

#[sqlx::test]
async fn sweep_deletes_the_raw_upload_of_a_failed_image(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (_, key) = fail_for_good(&h).await;
    age_file(&h, &key, PAST_GRACE);

    pranata::media::sweep_orphans(&h.state).await.unwrap();

    assert!(
        h.state.storage.get(&key).await.is_err(),
        "the raw upload still carries its metadata"
    );
}

#[sqlx::test]
async fn sweep_keeps_the_raw_upload_of_a_retried_image(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (file, key) = fail_for_good(&h).await;
    let again = h.upload("kegiatan.jpg", &file, None).await;
    assert_eq!(again.body["status"], "pending", "{}", again.body);
    age_file(&h, &key, PAST_GRACE);

    pranata::media::sweep_orphans(&h.state).await.unwrap();

    assert!(
        h.state.storage.get(&key).await.is_ok(),
        "waiting for its job"
    );
}

#[sqlx::test]
async fn sweep_waits_for_a_retry_in_flight(pool: PgPool) {
    let h = Harness::new(pool).await;
    let (file, key) = fail_for_good(&h).await;
    age_file(&h, &key, PAST_GRACE);

    // The re-upload holds the asset's row; the sweep lists the old file and
    // has to wait for it before it may decide.
    let mut retry = h.pool.begin().await.unwrap();
    sqlx::query!("SELECT id FROM media_assets FOR UPDATE")
        .fetch_one(&mut *retry)
        .await
        .unwrap();
    let (swept, ()) = tokio::join!(pranata::media::sweep_orphans(&h.state), async {
        common::wait_for_a_lock_wait(&h.pool).await;
        h.state
            .storage
            .put(&key, bytes::Bytes::from(file))
            .await
            .unwrap();
        sqlx::query!("UPDATE media_assets SET status = 'pending'")
            .execute(&mut *retry)
            .await
            .unwrap();
        retry.commit().await.unwrap();
    });
    swept.unwrap();

    assert!(
        h.state.storage.get(&key).await.is_ok(),
        "the retried upload's file must survive"
    );
}
