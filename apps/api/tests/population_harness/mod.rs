//! Helpers for the population tests. Each test binary takes this beside
//! `common`. Test-only SQL uses runtime queries so it stays out of `.sqlx/`.

#![allow(dead_code)]

use std::{
    io::Write,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

use axum::{
    Router,
    body::Body,
    http::{HeaderMap, Method, Request, StatusCode, header},
};
use http_body_util::BodyExt;
use pranata::{
    Config,
    access::Permission,
    auth,
    config::ResidentData,
    region_codes::VillageCode,
    village::{self, SetupChoices},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

use crate::common::{self, FixedClock, test_state_with_clock};

pub mod locked;

const PASSWORD: &str = "correct horse battery";

/// Where every population endpoint lies.
const PREFIX: &str = "/api/admin/population/";

pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    /// `null` when the answer is not JSON.
    pub body: Value,
    pub bytes: Vec<u8>,
}

/// A signed-in browser: the session cookie and its CSRF token.
pub struct Session {
    pub cookie: String,
    pub csrf: String,
}

/// A Village with RWs: Hamlet Mawar (RW 1 with RT 1 to 3) and Hamlet Melati
/// (RW 2 with RT 1).
pub struct Harness {
    pub pool: PgPool,
    pub clock: Arc<FixedClock>,
    pub app: Router,
    mode: ResidentData,
}

/// A client address nobody used before, so the per-IP limit on sign-in never
/// interferes.
fn fresh_ip() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("10.2.{}.{}", (n >> 8) & 255, n & 255)
}

pub fn assert_problem(reply: &Reply, status: StatusCode, code: &str) {
    assert_eq!(
        (reply.status, reply.body["code"].as_str()),
        (status, Some(code)),
        "{}",
        reply.body
    );
}

/// The dataset's own Village name may not appear in this repository.
pub async fn invented_village(h: &Harness) {
    sqlx::query(
        "UPDATE village SET name = 'Contoh', district = 'Contoh Hilir',
         regency = 'Kabupaten Contoh'",
    )
    .execute(&h.pool)
    .await
    .unwrap();
}

/// Every print's entry: which one, its changes and whom it names.
pub async fn prints(h: &Harness) -> Vec<(String, String, Value, Vec<Uuid>)> {
    sqlx::query_as(
        "SELECT object_id, summary, changes, resident_ids FROM audit_entries
         WHERE action = 'print' ORDER BY id",
    )
    .fetch_all(&h.pool)
    .await
    .unwrap()
}

/// What a print that must succeed says.
pub fn text_of(reply: &Reply) -> String {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    common::pdf_text(&reply.bytes).join("\n")
}

/// An Official in a Position, which is made unless it is the village head's.
/// Answers with the Tenure.
pub async fn tenure(h: &Harness, position: &str, name: &str, kind: &str) -> Uuid {
    sqlx::query(
        "INSERT INTO positions (kind, name, position) SELECT 'other', $1, 5
         WHERE NOT EXISTS (SELECT 1 FROM positions WHERE name = $1)",
    )
    .bind(position)
    .execute(&h.pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "WITH official AS (INSERT INTO officials (name) VALUES ($2) RETURNING id)
         INSERT INTO tenures (position_id, official_id, kind, starts_on)
         SELECT p.id, official.id, $3, '2026-01-01' FROM positions p, official WHERE p.name = $1
         RETURNING id",
    )
    .bind(position)
    .bind(name)
    .bind(kind)
    .fetch_one(&h.pool)
    .await
    .unwrap()
}

/// Whoever is asked to sign, in every golden text.
pub async fn office(h: &Harness) {
    tenure(h, "Kepala Desa", "Sri Contohwati", "definitive").await;
    tenure(h, "Sekretaris Desa", "Bagus Teladan", "definitive").await;
}

/// Every population operation of the API contract as `(method, path,
/// operation id)`, path parameters filled with the nil UUID and months with
/// the clock's own. Read from the document, so an endpoint added later is
/// covered without editing a test.
pub fn population_operations() -> Vec<(Method, String, String)> {
    let document = serde_json::to_value(pranata::openapi::document()).unwrap();
    let mut operations = Vec::new();
    for (path, item) in document["paths"].as_object().unwrap() {
        if !path.starts_with(PREFIX) {
            continue;
        }
        let filled: Vec<String> = path
            .split('/')
            .map(|part| {
                if part == "{month}" {
                    "2026-11".to_owned()
                } else if part.starts_with('{') {
                    Uuid::nil().to_string()
                } else {
                    part.to_owned()
                }
            })
            .collect();
        for (method, operation) in item.as_object().unwrap() {
            let Some(id) = operation["operationId"].as_str() else {
                continue;
            };
            operations.push((
                method.to_uppercase().parse().unwrap(),
                filled.join("/"),
                id.to_owned(),
            ));
        }
    }
    assert!(!operations.is_empty(), "no population operation found");
    operations
}

/// Where the Baseline is locked.
pub const BASELINE: &str = "/api/admin/population/baseline";

/// Where Families are kept.
pub const FAMILIES: &str = "/api/admin/population/families";
/// The numbers of [`family`]: its card, Sutrisno's NIK and Wagiyem's.
pub const CARD: &str = "9999990101200001";
pub const SUTRISNO: &str = "9999991203800001";
pub const WAGIYEM: &str = "9999995507830002";

/// The spec's example Family as the form sends it, at RT 3 of RW 1, under a
/// new id.
pub async fn family(h: &Harness) -> Value {
    json!({
        "id": Uuid::new_v4(),
        "updated_at": null,
        "rt_id": h.rt(1, 3).await,
        "card_number": CARD,
        "address": "Jl. Melati 7",
        "members": [
            {
                "nik": SUTRISNO, "name": "Sutrisno", "sex": "male",
                "relationship": "head", "birth_date": "1980-03-12",
            },
            {
                "nik": WAGIYEM, "name": "Wagiyem", "sex": "female",
                "relationship": "wife", "birth_date": "1983-07-15",
            },
        ],
    })
}

/// A member whose NIK is not known yet.
pub fn child(name: &str) -> Value {
    json!({"name": name, "sex": "male", "relationship": "child"})
}

/// Add a member to a Family's JSON.
pub fn add(family: &mut Value, member: Value) {
    family["members"].as_array_mut().unwrap().push(member);
}

/// Where a file is checked, and where it is taken over.
pub const IMPORT_CHECK: &str = "/api/admin/population/import/check";
pub const IMPORT: &str = "/api/admin/population/import";

/// A spreadsheet that `tools/import-fixtures/build.py` wrote.
pub fn import_fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/import")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// A workbook with one sheet, whose rows are given as they stand in it.
pub fn xlsx(rows: &str) -> Vec<u8> {
    xlsx_sheets(&[("Worksheet", rows)])
}

/// A workbook of sheets, each with its name and rows.
pub fn xlsx_sheets(sheets: &[(&str, &str)]) -> Vec<u8> {
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let relationships = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let package = "http://schemas.openxmlformats.org/package/2006/relationships";
    let each = |line: &dyn Fn(usize, &str) -> String| -> String {
        (1..)
            .zip(sheets)
            .map(|(number, (name, _))| line(number, name))
            .collect()
    };
    let named = each(&|number, name| {
        format!(r#"<sheet name="{name}" sheetId="{number}" r:id="rId{number}"/>"#)
    });
    let linked = each(&|number, _| {
        format!(
            r#"<Relationship Id="rId{number}" Type="{relationships}/worksheet"
            Target="worksheets/sheet{number}.xml"/>"#
        )
    });
    let mut parts = vec![
        (
            "_rels/.rels".to_owned(),
            format!(
                r#"<Relationships xmlns="{package}"><Relationship Id="rId1"
                Type="{relationships}/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml".to_owned(),
            format!(
                r#"<workbook xmlns="{main}" xmlns:r="{relationships}"><sheets>{named}</sheets></workbook>"#
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_owned(),
            format!(r#"<Relationships xmlns="{package}">{linked}</Relationships>"#),
        ),
    ];
    for (number, (_, rows)) in (1..).zip(sheets) {
        parts.push((
            format!("xl/worksheets/sheet{number}.xml"),
            format!(r#"<worksheet xmlns="{main}"><sheetData>{rows}</sheetData></worksheet>"#),
        ));
    }
    let mut file = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, xml) in parts {
        file.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        file.write_all(xml.as_bytes()).unwrap();
    }
    file.finish().unwrap().into_inner()
}

/// Send a file, and what its words mean, as the import screen does.
pub async fn import_file(
    h: &Harness,
    session: &Session,
    path: &str,
    file: &[u8],
    choices: Option<&Value>,
) -> Reply {
    const BOUNDARY: &str = "pranata-test-boundary";
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; \
         filename=\"warga.xls\"\r\nContent-Type: application/vnd.ms-excel\r\n\r\n"
    )
    .into_bytes();
    body.extend(file);
    if let Some(choices) = choices {
        body.extend(
            format!(
                "\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; \
                 name=\"choices\"\r\n\r\n{choices}"
            )
            .into_bytes(),
        );
    }
    body.extend(format!("\r\n--{BOUNDARY}--\r\n").into_bytes());
    h.request(
        Method::POST,
        path,
        Some(session),
        Some((
            format!("multipart/form-data; boundary={BOUNDARY}"),
            body.into(),
        )),
    )
    .await
}

impl Harness {
    /// Population data switched to `demo`.
    pub async fn new(pool: PgPool) -> Self {
        Self::with_mode(pool, ResidentData::Demo).await
    }

    /// A second harness on the same database finds the Village as the first
    /// left it.
    pub async fn with_mode(pool: PgPool, mode: ResidentData) -> Self {
        let clock = FixedClock::new();
        let mut state = test_state_with_clock(pool.clone(), clock.clone());
        state.config = Arc::new(Config {
            resident_data: mode,
            ..(*state.config).clone()
        });
        let harness = Self {
            app: pranata::app(state),
            pool,
            clock,
            mode,
        };
        harness.village().await;
        harness
    }

    async fn village(&self) {
        let code = VillageCode::parse("14.05.03.2002").unwrap();
        match village::init(&self.pool, &code, &SetupChoices::default(), None).await {
            Ok(_) => {}
            Err(village::InitError::AlreadyInitialised) => return,
            Err(error) => panic!("creating the village: {error}"),
        }
        for (name, rw, rts) in [("Mawar", 1_i16, 3_i16), ("Melati", 2, 1)] {
            let hamlet: Uuid = sqlx::query_scalar(
                "INSERT INTO region_units (level, name, position)
                 VALUES ('hamlet', $1, $2) RETURNING id",
            )
            .bind(name)
            .bind(i32::from(rw))
            .fetch_one(&self.pool)
            .await
            .unwrap();
            let unit: Uuid = sqlx::query_scalar(
                "INSERT INTO region_units (level, parent_id, number)
                 VALUES ('rw', $1, $2) RETURNING id",
            )
            .bind(hamlet)
            .bind(rw)
            .fetch_one(&self.pool)
            .await
            .unwrap();
            for number in 1..=rts {
                sqlx::query(
                    "INSERT INTO region_units (level, parent_id, number) VALUES ('rt', $1, $2)",
                )
                .bind(unit)
                .bind(number)
                .execute(&self.pool)
                .await
                .unwrap();
            }
        }
    }

    /// The id of RT `rt` in RW `rw`.
    pub async fn rt(&self, rw: i16, rt: i16) -> Uuid {
        sqlx::query_scalar(
            "SELECT rt.id FROM region_units rt JOIN region_units rw ON rw.id = rt.parent_id
             WHERE rt.level = 'rt' AND rw.number = $1 AND rt.number = $2",
        )
        .bind(rw)
        .bind(rt)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }

    /// Make it a Village without RWs, whose RTs lie in the Hamlets.
    pub async fn drop_rws(&self) {
        for statement in [
            "UPDATE region_units rt SET parent_id = rw.parent_id FROM region_units rw
             WHERE rt.level = 'rt' AND rw.id = rt.parent_id",
            "DELETE FROM region_units WHERE level = 'rw'",
            "UPDATE village SET region_has_rw = false",
        ] {
            sqlx::query(statement).execute(&self.pool).await.unwrap();
        }
    }

    /// Fill in what the lock asks for and tick every RT where Families are.
    pub async fn ready_to_lock(&self) {
        for statement in [
            "UPDATE residents SET birth_date = COALESCE(birth_date, '1990-01-02'),
                                  citizenship = COALESCE(citizenship, 'wni')",
            "INSERT INTO rt_checks (rt_id, checked_at, checked_by)
             SELECT DISTINCT f.rt_id, clock_timestamp(), (SELECT id FROM users LIMIT 1)
             FROM families f ON CONFLICT DO NOTHING",
        ] {
            sqlx::query(statement).execute(&self.pool).await.unwrap();
        }
    }

    /// Only the state of the lock, whatever is recorded and with nothing
    /// stored: for what looks no further. This month is the first.
    pub async fn lock_baseline(&self) {
        let mode = if self.mode == ResidentData::Real {
            "real"
        } else {
            "demo"
        };
        sqlx::query(
            "INSERT INTO population_state (mode, locked_at, first_month)
             VALUES ($1, $2, date_trunc('month', $2 AT TIME ZONE 'Asia/Jakarta')::date)
             ON CONFLICT (id) DO UPDATE
             SET locked_at = excluded.locked_at, first_month = excluded.first_month",
        )
        .bind(mode)
        .bind(self.clock.now_for_test())
        .execute(&self.pool)
        .await
        .unwrap();
    }

    /// A signed-in Administrator, who holds every Permission.
    pub async fn admin(&self) -> Session {
        let role = common::administrator_role(&self.pool).await;
        self.signed_in(role.0).await
    }

    /// A signed-in User whose Role grants `permissions` and what they include.
    pub async fn session(&self, permissions: &[Permission]) -> Session {
        let role: Uuid = sqlx::query_scalar("INSERT INTO roles (name) VALUES ($1) RETURNING id")
            .bind(format!("Peran {}", Uuid::new_v4()))
            .fetch_one(&self.pool)
            .await
            .unwrap();
        for permission in permissions {
            sqlx::query("INSERT INTO role_permissions (role_id, permission) VALUES ($1, $2)")
                .bind(role)
                .bind(permission.as_str())
                .execute(&self.pool)
                .await
                .unwrap();
        }
        self.signed_in(role).await
    }

    async fn signed_in(&self, role: Uuid) -> Session {
        let username = format!("u{}", Uuid::new_v4().simple());
        let hash = auth::password::hash_password(PASSWORD).unwrap();
        sqlx::query(
            "INSERT INTO users (username, display_name, password_hash, role_id)
             VALUES ($1, $1, $2, $3)",
        )
        .bind(&username)
        .bind(hash)
        .bind(role)
        .execute(&self.pool)
        .await
        .unwrap();
        let request = Request::builder()
            .method(Method::POST)
            .uri("/api/auth/login")
            .header("x-forwarded-for", fresh_ip())
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                json!({"username": username, "password": PASSWORD}).to_string(),
            ))
            .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let cookie = response.headers()[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
        Session {
            cookie,
            csrf: body["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    /// Save a new Family and answer with its `FamilyDetail`.
    pub async fn save(&self, session: &Session, family: &Value) -> Value {
        let reply = self.post(FAMILIES, session, family.clone()).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    /// Delete a Family as `family` has it, its token included.
    pub async fn remove(&self, session: &Session, family: &Value) -> Reply {
        let path = format!("{FAMILIES}/{}", family["id"].as_str().unwrap());
        let body = json!({"updated_at": family["updated_at"]});
        self.delete(&path, session, body).await
    }

    /// The Family as its form gets it, full numbers included.
    pub async fn form(&self, session: &Session, id: &Value) -> Value {
        let path = format!("{FAMILIES}/{}/reveal", id.as_str().unwrap());
        let reply = self.post(&path, session, json!({})).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// Send a request with an empty JSON body on everything but `GET`.
    pub async fn send(&self, method: Method, path: &str, session: &Session) -> Reply {
        let body = (method != Method::GET).then(|| json!({}));
        self.call(method, path, Some(session), body).await
    }

    pub async fn get(&self, path: &str, session: &Session) -> Reply {
        self.call(Method::GET, path, Some(session), None).await
    }

    pub async fn post(&self, path: &str, session: &Session, body: Value) -> Reply {
        self.call(Method::POST, path, Some(session), Some(body))
            .await
    }

    pub async fn put(&self, path: &str, session: &Session, body: Value) -> Reply {
        self.call(Method::PUT, path, Some(session), Some(body))
            .await
    }

    pub async fn delete(&self, path: &str, session: &Session, body: Value) -> Reply {
        self.call(Method::DELETE, path, Some(session), Some(body))
            .await
    }

    pub async fn call(
        &self,
        method: Method,
        path: &str,
        session: Option<&Session>,
        body: Option<Value>,
    ) -> Reply {
        let body = body.map(|body| ("application/json".to_owned(), body.to_string().into()));
        self.request(method, path, session, body).await
    }

    /// Send a body of any content type.
    pub async fn request(
        &self,
        method: Method,
        path: &str,
        session: Option<&Session>,
        body: Option<(String, Body)>,
    ) -> Reply {
        let mut request = Request::builder().method(method.clone()).uri(path);
        if let Some(session) = session {
            request = request.header(header::COOKIE, &session.cookie);
            if method != Method::GET {
                request = request.header("x-csrf-token", &session.csrf);
            }
        }
        let body = match body {
            Some((kind, body)) => {
                request = request.header(header::CONTENT_TYPE, kind);
                body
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
            headers: parts.headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            bytes: bytes.to_vec(),
        }
    }
}
