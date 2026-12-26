//! Shared helpers for integration tests.

use std::{
    io::{Read, Write},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use async_trait::async_trait;
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use bytes::Bytes;
use http_body_util::BodyExt;
use pranata::{
    AppState, Config, HashLimiter,
    auth::session::SessionClock,
    cache_purge::Purger,
    media::{LocalStorage, Storage, storage::StoredFile},
};
use secrecy::SecretString;
use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use tower::ServiceExt;

/// A clock that only moves when a test says so.
pub struct FixedClock(Mutex<OffsetDateTime>);

impl FixedClock {
    /// Start at a fixed instant (2026-11-25 08:00 UTC).
    #[must_use]
    #[allow(dead_code)]
    pub fn new() -> Arc<Self> {
        let start = OffsetDateTime::from_unix_timestamp(1_795_593_600).expect("valid timestamp");
        Arc::new(Self(Mutex::new(start)))
    }

    #[allow(dead_code)]
    pub fn now_for_test(&self) -> OffsetDateTime {
        *self.0.lock().expect("clock lock")
    }

    #[allow(dead_code)]
    pub fn advance(&self, by: Duration) {
        *self.0.lock().expect("clock lock") += by;
    }
}

impl SessionClock for FixedClock {
    fn now(&self) -> OffsetDateTime {
        *self.0.lock().expect("clock lock")
    }
}

/// URL of a process-wide stand-in web server that answers every request
/// with 204, so jobs that purge the cache succeed in tests that do not care.
fn ok_web_url() -> &'static str {
    static URL: OnceLock<String> = OnceLock::new();
    URL.get_or_init(|| {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stand-in web");
        let url = format!("http://{}", listener.local_addr().expect("local addr"));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let mut buf = [0_u8; 4096];
                    let _ = stream.read(&mut buf);
                    let _ =
                        stream.write_all(b"HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n");
                });
            }
        });
        url
    })
}

/// Build an `AppState` around the pool handed out by `#[sqlx::test]`, using the
/// system clock.
#[must_use]
#[allow(dead_code)]
pub fn test_state(pool: PgPool) -> AppState {
    test_state_with_clock(pool, Arc::new(pranata::auth::session::SystemClock))
}

/// Like [`test_state`], with an injected clock.
#[must_use]
pub fn test_state_with_clock(pool: PgPool, clock: Arc<dyn SessionClock>) -> AppState {
    test_state_with(pool, clock, ok_web_url())
}

/// Like [`test_state`], with the web server's internal URL (where cache
/// purges go) set to `web_internal_url`.
#[must_use]
#[allow(dead_code)]
pub fn test_state_with_web(pool: PgPool, web_internal_url: &str) -> AppState {
    test_state_with(
        pool,
        Arc::new(pranata::auth::session::SystemClock),
        web_internal_url,
    )
}

fn test_state_with(pool: PgPool, clock: Arc<dyn SessionClock>, web_internal_url: &str) -> AppState {
    // Every state gets its own media directory, so tests never see each
    // other's files.
    let media_dir =
        std::env::temp_dir().join(format!("pranata-test-media-{}", uuid::Uuid::new_v4()));
    let config = Config {
        database_url: String::new(),
        public_origin: "http://localhost:3000".parse().expect("valid url"),
        web_internal_url: web_internal_url.parse().expect("valid url"),
        purge_token: SecretString::from("test-purge-token"),
        media_dir: media_dir.clone(),
        listen: "127.0.0.1:0".parse().expect("valid addr"),
        resident_data: pranata::config::ResidentData::Off,
    };
    let purger = Purger::new(&config).expect("purger");
    let webauthn = pranata::auth::passkey::relying_party(&config.public_origin).expect("webauthn");
    AppState {
        db: pool,
        config: Arc::new(config),
        purger,
        clock,
        hasher: HashLimiter::new(2).expect("dummy hash"),
        storage: Arc::new(LocalStorage::new(media_dir)),
        webauthn: Arc::new(webauthn),
        printer: pranata::print::Printer::new().expect("print engine"),
        sheets: pranata::population::import::SheetReader::new(env!("CARGO_BIN_EXE_pranata").into()),
    }
}

/// The built-in Administrator Role, created by the migrations.
#[allow(dead_code)]
pub async fn administrator_role(pool: &PgPool) -> pranata::ids::RoleId {
    pranata::access::administrator_role(pool)
        .await
        .expect("the Administrator Role exists")
}

/// Give a Role a Permission this release does not know, as a rollback from a
/// newer release leaves it (D-71).
#[allow(dead_code)]
pub async fn grant_unknown(pool: &PgPool, role: pranata::ids::RoleId) {
    sqlx::query(
        "ALTER TABLE role_permissions DROP CONSTRAINT IF EXISTS role_permissions_permission_check",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO role_permissions (role_id, permission) VALUES ($1, 'letter.write')")
        .bind(role.0)
        .execute(pool)
        .await
        .unwrap();
}

/// Assert that every route answers an empty JSON body with 403
/// `sudo_required`. The session behind `cookie` must hold every Permission
/// the routes check and must not be in Sudo Mode.
#[allow(dead_code)]
pub async fn assert_needs_sudo(app: &Router, cookie: &str, csrf: &str, routes: &[(Method, &str)]) {
    for (method, uri) in routes {
        let request = Request::builder()
            .method(method.clone())
            .uri(*uri)
            .header(header::COOKIE, format!("pranata_session={cookie}"))
            .header("x-csrf-token", csrf)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap_or_default();
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}: {body}");
        assert_eq!(body["code"], "sudo_required", "{method} {uri}: {body}");
    }
}

/// Wait until `count` connections to this test's database wait for a lock.
#[allow(dead_code)]
pub async fn wait_for_lock_waits(pool: &PgPool, count: i64) {
    for _ in 0..500 {
        let waiting = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM pg_stat_activity
               WHERE datname = current_database() AND wait_event_type = 'Lock'"#
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting >= count {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("fewer than {count} requests waited for a lock");
}

/// Wait until a connection to this test's database waits for a row lock.
#[allow(dead_code)]
pub async fn wait_for_a_lock_wait(pool: &PgPool) {
    wait_for_lock_waits(pool, 1).await;
}

/// Open a transaction that holds `user`'s row `FOR NO KEY UPDATE`, the lock
/// every write to a User takes, until the caller commits or drops it.
#[allow(dead_code)]
pub async fn lock_user(
    pool: &PgPool,
    user: pranata::ids::UserId,
) -> sqlx::Transaction<'static, sqlx::Postgres> {
    let mut holder = pool.begin().await.unwrap();
    sqlx::query!(
        "SELECT id FROM users WHERE id = $1 FOR NO KEY UPDATE",
        user.0
    )
    .fetch_one(&mut *holder)
    .await
    .unwrap();
    holder
}

/// A [`Storage`] that records every path written, for tests that must prove a
/// file existed before they check it is gone.
#[allow(dead_code)]
pub struct RecordingStorage {
    inner: LocalStorage,
    puts: Mutex<Vec<String>>,
}

#[allow(dead_code)]
impl RecordingStorage {
    #[must_use]
    pub fn new(inner: LocalStorage) -> Arc<Self> {
        Arc::new(Self {
            inner,
            puts: Mutex::new(Vec::new()),
        })
    }

    /// Every path written so far, in order.
    pub fn puts(&self) -> Vec<String> {
        self.puts.lock().expect("puts lock").clone()
    }
}

#[async_trait]
impl Storage for RecordingStorage {
    async fn put(&self, rel: &str, bytes: Bytes) -> anyhow::Result<()> {
        self.inner.put(rel, bytes).await?;
        self.puts.lock().expect("puts lock").push(rel.to_owned());
        Ok(())
    }

    async fn get(&self, rel: &str) -> anyhow::Result<Bytes> {
        self.inner.get(rel).await
    }

    async fn delete(&self, rel: &str) -> anyhow::Result<()> {
        self.inner.delete(rel).await
    }

    async fn modified(&self, rel: &str) -> anyhow::Result<Option<time::OffsetDateTime>> {
        self.inner.modified(rel).await
    }

    async fn list(&self, prefix: &str) -> anyhow::Result<Vec<StoredFile>> {
        self.inner.list(prefix).await
    }
}

/// A [`Storage`] whose next few deletes fail, as a full or unreachable disk
/// would; everything else passes through.
#[allow(dead_code)]
pub struct FlakyStorage {
    inner: LocalStorage,
    failing_deletes: AtomicUsize,
}

#[allow(dead_code)]
impl FlakyStorage {
    #[must_use]
    pub fn new(inner: LocalStorage) -> Arc<Self> {
        Arc::new(Self {
            inner,
            failing_deletes: AtomicUsize::new(0),
        })
    }

    /// Make the next `n` deletes fail.
    pub fn fail_deletes(&self, n: usize) {
        self.failing_deletes.store(n, Ordering::SeqCst);
    }
}

#[async_trait]
impl Storage for FlakyStorage {
    async fn put(&self, rel: &str, bytes: Bytes) -> anyhow::Result<()> {
        self.inner.put(rel, bytes).await
    }

    async fn get(&self, rel: &str) -> anyhow::Result<Bytes> {
        self.inner.get(rel).await
    }

    async fn delete(&self, rel: &str) -> anyhow::Result<()> {
        let fails = self
            .failing_deletes
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok();
        anyhow::ensure!(!fails, "storage refused to delete {rel}");
        self.inner.delete(rel).await
    }

    async fn modified(&self, rel: &str) -> anyhow::Result<Option<time::OffsetDateTime>> {
        self.inner.modified(rel).await
    }

    async fn list(&self, prefix: &str) -> anyhow::Result<Vec<StoredFile>> {
        self.inner.list(prefix).await
    }
}

/// An Audit Entry as `(action, object_type, object_id, changed fields)`.
#[allow(dead_code)]
pub type AuditLine = (String, String, String, Vec<String>);

/// Every Audit Entry that is not about a session, oldest first. A runtime
/// query, so it stays out of `.sqlx/`.
#[allow(dead_code)]
pub async fn audit_log(pool: &sqlx::PgPool) -> Vec<AuditLine> {
    let rows: Vec<(String, String, String, serde_json::Value)> = sqlx::query_as(
        "SELECT action, object_type, object_id, changes FROM audit_entries
         WHERE action NOT IN ('sign_in', 'sign_out', 'reauthenticate') ORDER BY id",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    rows.into_iter()
        .map(|(action, object_type, object_id, changes)| {
            let fields = changes
                .as_array()
                .unwrap()
                .iter()
                .map(|change| change["field"].as_str().unwrap().to_owned())
                .collect();
            (action, object_type, object_id, fields)
        })
        .collect()
}

/// The [`AuditLine`] a write is expected to leave.
#[allow(dead_code)]
pub fn audit_line(action: &str, object_type: &str, object_id: &str, fields: &[&str]) -> AuditLine {
    (
        action.to_owned(),
        object_type.to_owned(),
        object_id.to_owned(),
        fields.iter().map(|&field| field.to_owned()).collect(),
    )
}

/// Collects tracing output so a test can search it.
#[derive(Clone, Default)]
pub struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl LogBuffer {
    /// Everything logged so far.
    #[must_use]
    #[allow(dead_code)]
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().expect("log lock").clone()).expect("utf-8 logs")
    }
}

impl Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("log lock").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Install (once per test binary) a process-wide subscriber that writes into a
/// buffer. A per-thread subscriber is unreliable here: tracing caches callsite
/// interest globally, so parallel tests without one can switch spans off.
#[allow(dead_code)]
pub fn capture_logs() -> LogBuffer {
    static LOGS: OnceLock<LogBuffer> = OnceLock::new();
    LOGS.get_or_init(|| {
        let logs = LogBuffer::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_global_default(subscriber).expect("one global subscriber");
        logs
    })
    .clone()
}

/// The text of each page of a PDF.
#[allow(dead_code)]
pub fn pdf_text(pdf: &[u8]) -> Vec<String> {
    pdf_extract::extract_text_from_mem_by_pages(pdf).expect("a readable PDF")
}

/// Compare a print's pages and text with `tests/golden/<name>.txt`. Run with
/// `UPDATE_GOLDEN=1` to write the file after an intended change, and read the
/// diff before committing it.
#[allow(dead_code)]
pub fn assert_golden(name: &str, pdf: &[u8]) {
    use std::fmt::Write as _;

    let pages = pdf_text(pdf);
    let mut text = format!("pages: {}\n", pages.len());
    for (index, page) in pages.iter().enumerate() {
        writeln!(text, "--- page {} ---\n{}", index + 1, page.trim()).expect("writing to a string");
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(format!("{name}.txt"));
    if std::env::var("UPDATE_GOLDEN").is_ok_and(|value| value == "1") {
        std::fs::create_dir_all(path.parent().expect("a parent")).expect("golden directory");
        std::fs::write(&path, text).expect("golden file written");
        return;
    }
    let golden = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}; run with UPDATE_GOLDEN=1", path.display()));
    assert_eq!(text, golden, "{} differs", path.display());
}
