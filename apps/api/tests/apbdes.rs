mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use common::{audit_line, audit_log};
use content_harness::{Harness, Reply, Session};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;

const ADMIN: &str = "/api/admin/apbdes";
const PUBLIC: &str = "/api/public/apbdes";
/// The lines that differ between two [`amounts`] bases: every one but the
/// expenditures, which stay zero.
const CHANGED_LINES: [&str; 13] = [
    "financing.receipts",
    "income.add",
    "income.dana_desa",
    "income.other",
    "income.pad",
    "income.province_aid",
    "income.regency_aid",
    "income.tax_share",
    "spending.community",
    "spending.development",
    "spending.emergency",
    "spending.empowerment",
    "spending.governance",
];

/// All fourteen lines: income lines are `base`, spending lines half of it and
/// financing receipts a tenth, so totals are easy to predict.
fn amounts(base: i64) -> Value {
    json!({
        "income": {"pad": base, "dana_desa": base, "tax_share": base, "add": base,
                   "province_aid": base, "regency_aid": base, "other": base},
        "spending": {"governance": base / 2, "development": base / 2, "community": base / 2,
                     "empowerment": base / 2, "emergency": base / 2},
        "financing": {"receipts": base / 10, "expenditures": 0},
    })
}

fn version(adopted_on: &str, base: i64) -> Value {
    json!({"adopted_on": adopted_on, "amounts": amounts(base)})
}

impl Harness {
    async fn apbdes(&self, method: Method, uri: &str, body: Option<Value>) -> Reply {
        self.call(&self.admin, method, uri, body).await
    }

    async fn add_version(&self, year: i32, adopted_on: &str, base: i64) -> Reply {
        self.apbdes(
            Method::POST,
            &format!("{ADMIN}/{year}/versions"),
            Some(version(adopted_on, base)),
        )
        .await
    }

    async fn created_version(&self, year: i32, adopted_on: &str, base: i64) -> Value {
        let reply = self.add_version(year, adopted_on, base).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    async fn put_realisation(
        &self,
        year: i32,
        semester: i32,
        base: i64,
        updated_at: &Value,
    ) -> Reply {
        self.apbdes(
            Method::PUT,
            &format!("{ADMIN}/{year}/realisations/{semester}"),
            Some(json!({"amounts": amounts(base), "updated_at": updated_at})),
        )
        .await
    }

    async fn year(&self, year: i32) -> Value {
        let reply = self
            .apbdes(Method::GET, &format!("{ADMIN}/{year}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn open_sudo(&self) {
        let reply = self
            .apbdes(
                Method::POST,
                "/api/auth/sudo",
                Some(json!({"password": content_harness::PASSWORD})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    }

    async fn audit_count(&self, object_type: &str, action: &str) -> i64 {
        sqlx::query_scalar(
            "SELECT count(*) FROM audit_entries WHERE object_type = $1 AND action = $2",
        )
        .bind(object_type)
        .bind(action)
        .fetch_one(&self.pool)
        .await
        .unwrap()
    }
}

fn numbers(year: &Value) -> Vec<i64> {
    year["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["number"].as_i64().unwrap())
        .collect()
}

#[sqlx::test]
async fn first_version_is_initial_and_amendments_follow(pool: PgPool) {
    let h = Harness::new(pool).await;
    let first = h.created_version(2026, "2025-12-20", 1_000).await;
    let second = h.created_version(2026, "2026-09-01", 2_000).await;
    assert_eq!(first["number"], 1);
    assert_eq!(second["number"], 2);
    assert_eq!(first["totals"]["income"], 7_000);
    assert_eq!(first["totals"]["spending"], 2_500);
    assert_eq!(first["totals"]["surplus"], 4_500);
    assert_eq!(first["totals"]["net_financing"], 100);
    assert_eq!(first["totals"]["remaining"], 4_600);
    let year = h.year(2026).await;
    assert_eq!(numbers(&year), [1, 2]);
    assert_eq!(year["versions"][0]["amounts"]["income"]["pad"], 1_000);
    assert_eq!(year["versions"][1]["amounts"]["income"]["pad"], 2_000);
    let list = h.apbdes(Method::GET, ADMIN, None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body[0]["fiscal_year"], 2026);
    assert_eq!(list.body[0]["versions"].as_array().unwrap().len(), 2);
    assert_eq!(list.body[0]["semesters"], json!([]));
}

#[sqlx::test]
async fn years_list_newest_first_and_unknown_year_is_404(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created_version(2025, "2025-01-10", 100).await;
    h.created_version(2027, "2027-01-10", 100).await;
    let list = h.apbdes(Method::GET, ADMIN, None).await;
    let years: Vec<i64> = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|y| y["fiscal_year"].as_i64().unwrap())
        .collect();
    assert_eq!(years, [2027, 2025]);
    let missing = h.apbdes(Method::GET, &format!("{ADMIN}/2026"), None).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND);
    assert_eq!(missing.code(), "apbdes_year_not_found");
    let bad = h.apbdes(Method::GET, &format!("{ADMIN}/1999"), None).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.body);
    assert_eq!(bad.field_error(), ("year", "year_invalid"));
    let bad = h.apbdes(Method::GET, &format!("{ADMIN}/abc"), None).await;
    assert_eq!(bad.field_error(), ("year", "year_invalid"));
}

#[sqlx::test]
async fn adoption_date_rules(pool: PgPool) {
    let h = Harness::new(pool).await;
    for date in ["2024-12-31", "2027-01-01"] {
        let reply = h.add_version(2026, date, 100).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.body
        );
        assert_eq!(
            reply.field_error(),
            ("adopted_on", "adopted_on_outside_year")
        );
    }
    // The first day of the year before and the last day of the year are in.
    let first = h.created_version(2026, "2025-01-01", 100).await;
    h.created_version(2026, "2026-12-31", 100).await;
    let early = h.add_version(2026, "2026-06-30", 100).await;
    assert_eq!(
        early.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        early.body
    );
    assert_eq!(
        early.field_error(),
        ("adopted_on", "adopted_before_previous")
    );
    // The same day as the previous version is allowed.
    h.created_version(2026, "2026-12-31", 100).await;
    // A correction obeys the same rules, against the version before it.
    let id = first["id"].as_str().unwrap();
    let moved = h
        .apbdes(
            Method::PUT,
            &format!("{ADMIN}/versions/{id}"),
            Some(json!({
                "adopted_on": "2028-01-01",
                "amounts": amounts(100),
                "updated_at": first["updated_at"],
            })),
        )
        .await;
    assert_eq!(
        moved.field_error(),
        ("adopted_on", "adopted_on_outside_year")
    );
    assert_eq!(numbers(&h.year(2026).await), [1, 2, 3]);
}

#[sqlx::test]
async fn amount_validation_reports_every_line(pool: PgPool) {
    let h = Harness::new(pool).await;
    let mut body = version("2026-01-10", 100);
    body["amounts"]["income"]["pad"] = json!(1500.5);
    body["amounts"]["income"]["add"] = json!(-1);
    body["amounts"]["spending"]["emergency"] = json!(1_000_000_000_000_001_i64);
    let reply = h
        .apbdes(Method::POST, &format!("{ADMIN}/2026/versions"), Some(body))
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.code(), "validation_failed");
    assert_eq!(
        reply.body["errors"],
        json!([
            {"field": "amounts.income.pad", "code": "amount_not_whole"},
            {"field": "amounts.income.add", "code": "amount_negative"},
            {"field": "amounts.spending.emergency", "code": "amount_too_large"},
        ])
    );
    let missing = h.apbdes(Method::GET, &format!("{ADMIN}/2026"), None).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "nothing was saved");
}

#[sqlx::test]
async fn realisation_needs_a_version(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h.put_realisation(2026, 1, 100, &Value::Null).await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.code(), "apbdes_no_version");
}

#[sqlx::test]
async fn realisation_overrun_is_a_warning(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created_version(2026, "2026-01-10", 1_000).await;
    let ok = h.put_realisation(2026, 1, 1_000, &Value::Null).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
    assert_eq!(ok.body["warnings"], json!([]));
    // Semester II is compared with the latest version: it exceeds every income
    // line (the spending and receipts lines round to the same amounts).
    let over = h.put_realisation(2026, 2, 1_001, &Value::Null).await;
    assert_eq!(over.status, StatusCode::OK, "{}", over.body);
    let warnings = over.body["warnings"].as_array().unwrap();
    assert!(warnings.contains(&json!(
        {"semester": 2, "line": "income.pad", "kind": "overrun"}
    )));
    assert_eq!(warnings.len(), 7);
    assert_eq!(h.year(2026).await["warnings"], over.body["warnings"]);
    // Semester II below Semester I is a warning too.
    let semester_one = h.year(2026).await["realisations"][0]["updated_at"].clone();
    let low = h.put_realisation(2026, 1, 2_000, &semester_one).await;
    assert_eq!(low.status, StatusCode::OK, "{}", low.body);
    let kinds: Vec<&str> = low.body["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w["kind"] == "decreased")
        .map(|w| w["line"].as_str().unwrap())
        .collect();
    // Every line but the zero expenditures falls from Semester I to II.
    assert_eq!(kinds.len(), 13, "{}", low.body["warnings"]);
}

#[sqlx::test]
async fn realisation_writes_are_guarded_audited_and_purged(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created_version(2026, "2026-01-10", 1_000).await;
    let jobs = h.purge_jobs().await;
    let created = h.put_realisation(2026, 1, 500, &Value::Null).await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audit_count("apbdes_realisation", "create").await, 1);
    let at = created.body["realisations"][0]["updated_at"].clone();
    assert_eq!(created.body["realisations"][0]["totals"]["income"], 3_500);
    // A second create is stale: the row exists.
    let again = h.put_realisation(2026, 1, 600, &Value::Null).await;
    assert_eq!(again.status, StatusCode::CONFLICT, "{}", again.body);
    assert_eq!(again.code(), "stale_write");
    // Same amounts: nothing recorded, nothing purged.
    let same = h.put_realisation(2026, 1, 500, &at).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audit_count("apbdes_realisation", "update").await, 0);
    // A change records the diff of the changed lines.
    let changed = h.put_realisation(2026, 1, 600, &at).await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(h.purge_jobs().await, jobs + 2);
    let log = audit_log(&h.pool).await;
    assert_eq!(
        log[2..],
        [
            audit_line("create", "apbdes_realisation", "2026-1", &[]),
            audit_line("update", "apbdes_realisation", "2026-1", &CHANGED_LINES),
        ]
    );
    let stale = h.put_realisation(2026, 1, 700, &at).await;
    assert_eq!(stale.code(), "stale_write");
    let semester = h.put_realisation(2026, 3, 700, &Value::Null).await;
    assert_eq!(semester.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(semester.field_error(), ("semester", "invalid"));
    let year = h.put_realisation(1999, 1, 700, &Value::Null).await;
    assert_eq!(year.field_error(), ("year", "year_invalid"));
}

#[sqlx::test]
async fn version_writes_are_guarded_audited_and_purged(pool: PgPool) {
    let h = Harness::new(pool).await;
    let jobs = h.purge_jobs().await;
    let created = h.created_version(2026, "2026-01-10", 1_000).await;
    let id = created["id"].as_str().unwrap();
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audit_count("apbdes_version", "create").await, 1);
    let uri = format!("{ADMIN}/versions/{id}");
    let body = |date: &str, base: i64, at: &Value| json!({"adopted_on": date, "amounts": amounts(base), "updated_at": at});
    let same = h
        .apbdes(
            Method::PUT,
            &uri,
            Some(body("2026-01-10", 1_000, &created["updated_at"])),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(same.body["updated_at"], created["updated_at"]);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audit_count("apbdes_version", "update").await, 0);
    let changed = h
        .apbdes(
            Method::PUT,
            &uri,
            Some(body("2026-01-11", 1_100, &created["updated_at"])),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(changed.body["number"], 1);
    assert_eq!(changed.body["adopted_on"], "2026-01-11");
    assert_eq!(h.purge_jobs().await, jobs + 2);
    assert_eq!(h.audit_count("apbdes_version", "update").await, 1);
    let mut fields = vec!["adopted_on"];
    fields.extend(CHANGED_LINES);
    assert_eq!(
        audit_log(&h.pool).await[1..],
        [
            audit_line("create", "apbdes_version", id, &[]),
            audit_line("update", "apbdes_version", id, &fields),
        ]
    );
    let stale = h
        .apbdes(
            Method::PUT,
            &uri,
            Some(body("2026-01-12", 900, &created["updated_at"])),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.body);
    assert_eq!(stale.code(), "stale_write");
    let unknown = h
        .apbdes(
            Method::PUT,
            &format!("{ADMIN}/versions/{}", uuid::Uuid::new_v4()),
            Some(body("2026-01-12", 900, &created["updated_at"])),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    assert_eq!(unknown.code(), "apbdes_version_not_found");
    let malformed = h
        .apbdes(Method::DELETE, &format!("{ADMIN}/versions/nope"), None)
        .await;
    assert_eq!(malformed.code(), "apbdes_version_not_found");
}

#[sqlx::test]
async fn only_the_latest_version_is_deleted_with_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let first = h.created_version(2026, "2026-01-10", 1_000).await;
    let second = h.created_version(2026, "2026-08-10", 2_000).await;
    let (first, second) = (
        first["id"].as_str().unwrap(),
        second["id"].as_str().unwrap(),
    );
    h.put_realisation(2026, 1, 500, &Value::Null).await;
    // Sign-in opened the Sudo window: the domain rule is reached.
    let refused = h
        .apbdes(Method::DELETE, &format!("{ADMIN}/versions/{first}"), None)
        .await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.body);
    assert_eq!(refused.code(), "version_not_latest");
    assert_eq!(numbers(&h.year(2026).await), [1, 2]);

    h.clock.advance(Duration::minutes(11));
    let no_sudo = h
        .apbdes(Method::DELETE, &format!("{ADMIN}/versions/{second}"), None)
        .await;
    assert_eq!(no_sudo.status, StatusCode::FORBIDDEN, "{}", no_sudo.body);
    assert_eq!(no_sudo.code(), "sudo_required");
    assert_eq!(numbers(&h.year(2026).await), [1, 2]);

    h.open_sudo().await;
    let jobs = h.purge_jobs().await;
    let deleted = h
        .apbdes(Method::DELETE, &format!("{ADMIN}/versions/{second}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audit_count("apbdes_version", "delete").await, 1);
    assert_eq!(
        audit_log(&h.pool).await.last(),
        Some(&audit_line("delete", "apbdes_version", second, &[]))
    );
    let year = h.year(2026).await;
    assert_eq!(numbers(&year), [1]);
    assert_eq!(year["realisations"].as_array().unwrap().len(), 1);

    // The last version of a year takes the realisations with it.
    let last = h
        .apbdes(Method::DELETE, &format!("{ADMIN}/versions/{first}"), None)
        .await;
    assert_eq!(last.status, StatusCode::NO_CONTENT, "{}", last.body);
    let gone = h.apbdes(Method::GET, &format!("{ADMIN}/2026"), None).await;
    assert_eq!(gone.code(), "apbdes_year_not_found");
    let log = audit_log(&h.pool).await;
    assert_eq!(
        log[log.len() - 2..],
        [
            audit_line("delete", "apbdes_version", first, &[]),
            audit_line("delete", "apbdes_realisation", "2026-1", &[]),
        ]
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM apbdes_realisations")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    assert_eq!(rows, 0);
    // A number freed by a delete is handed out again.
    let again = h.created_version(2026, "2026-02-01", 100).await;
    assert_eq!(again["number"], 1);
}

#[sqlx::test]
async fn deleting_a_realisation_needs_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created_version(2026, "2026-01-10", 1_000).await;
    h.put_realisation(2026, 1, 500, &Value::Null).await;
    let uri = format!("{ADMIN}/2026/realisations/1");
    h.clock.advance(Duration::minutes(11));
    let refused = h.apbdes(Method::DELETE, &uri, None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);
    assert_eq!(refused.code(), "sudo_required");
    assert_eq!(
        h.year(2026).await["realisations"].as_array().unwrap().len(),
        1
    );
    h.open_sudo().await;
    let jobs = h.purge_jobs().await;
    let deleted = h.apbdes(Method::DELETE, &uri, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audit_count("apbdes_realisation", "delete").await, 1);
    assert_eq!(
        audit_log(&h.pool).await.last(),
        Some(&audit_line("delete", "apbdes_realisation", "2026-1", &[]))
    );
    assert_eq!(
        h.year(2026).await["realisations"].as_array().unwrap().len(),
        0
    );
    let missing = h.apbdes(Method::DELETE, &uri, None).await;
    assert_eq!(missing.status, StatusCode::NOT_FOUND, "{}", missing.body);
}

#[sqlx::test]
async fn concurrent_amendments_get_distinct_numbers(pool: PgPool) {
    let h = Harness::new(pool).await;
    h.created_version(2026, "2026-01-10", 1_000).await;
    let (a, b, c) = tokio::join!(
        h.add_version(2026, "2026-03-01", 1_100),
        h.add_version(2026, "2026-03-01", 1_200),
        h.add_version(2026, "2026-03-01", 1_300),
    );
    let mut got = Vec::new();
    for reply in [a, b, c] {
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        got.push(reply.body["number"].as_i64().unwrap());
    }
    got.sort_unstable();
    assert_eq!(got, [2, 3, 4]);
}

async fn assert_forbidden(h: &Harness, session: &Session, method: Method, uri: &str, body: Value) {
    let reply = h.call(session, method.clone(), uri, Some(body)).await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
    assert_eq!(reply.code(), "permission_denied", "{method} {uri}");
}

#[sqlx::test]
async fn budget_routes_need_budget_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.created_version(2026, "2026-01-10", 1_000).await;
    let id = created["id"].as_str().unwrap();
    let publisher = h.user_with("penerbit", &["content.publish"]).await;
    for uri in [ADMIN.to_owned(), format!("{ADMIN}/2026")] {
        let reply = h.call(&publisher, Method::GET, &uri, None).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "GET {uri}");
        assert_eq!(reply.code(), "permission_denied");
    }
    let put = json!({"adopted_on": "2026-01-10", "amounts": amounts(1), "updated_at": null});
    let realisation = json!({"amounts": amounts(1), "updated_at": null});
    assert_forbidden(
        &h,
        &publisher,
        Method::POST,
        &format!("{ADMIN}/2026/versions"),
        version("2026-01-10", 1),
    )
    .await;
    assert_forbidden(
        &h,
        &publisher,
        Method::PUT,
        &format!("{ADMIN}/versions/{id}"),
        put,
    )
    .await;
    assert_forbidden(
        &h,
        &publisher,
        Method::DELETE,
        &format!("{ADMIN}/versions/{id}"),
        json!({}),
    )
    .await;
    assert_forbidden(
        &h,
        &publisher,
        Method::PUT,
        &format!("{ADMIN}/2026/realisations/1"),
        realisation,
    )
    .await;
    assert_forbidden(
        &h,
        &publisher,
        Method::DELETE,
        &format!("{ADMIN}/2026/realisations/1"),
        json!({}),
    )
    .await;
    let budget = h.user_with("bendahara", &["budget.manage"]).await;
    let reply = h.call(&budget, Method::GET, ADMIN, None).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
}

#[sqlx::test]
async fn public_apbdes_shows_the_latest_version_and_semester(pool: PgPool) {
    let h = Harness::new(pool).await;
    let none = h.public(PUBLIC).await;
    assert_eq!(none.status, StatusCode::NOT_FOUND, "{}", none.body);
    assert_eq!(none.code(), "apbdes_year_not_found");
    h.created_version(2025, "2025-01-10", 400).await;
    h.created_version(2026, "2026-01-10", 1_000).await;
    h.created_version(2026, "2026-08-10", 2_000).await;
    h.put_realisation(2026, 1, 600, &Value::Null).await;
    h.put_realisation(2026, 2, 1_000, &Value::Null).await;

    let page = h.public(PUBLIC).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(page.body["fiscal_year"], 2026);
    assert_eq!(page.body["years"], json!([2026, 2025]));
    assert_eq!(
        page.body["version"],
        json!({"number": 2, "adopted_on": "2026-08-10"})
    );
    assert_eq!(page.body["amounts"]["income"]["pad"], 2_000);
    assert_eq!(page.body["totals"]["income"], 14_000);
    let shares = page.body["spending_shares"].as_array().unwrap();
    assert_eq!(shares.len(), 5);
    assert_eq!(
        shares[0],
        json!({"line": "spending.governance", "basis_points": 2_000})
    );
    let realisation = &page.body["realisation"];
    assert_eq!(realisation["semester"], 2);
    assert_eq!(realisation["totals"]["income"], 7_000);
    let lines = realisation["basis_points"].as_array().unwrap();
    assert_eq!(lines.len(), 14);
    assert_eq!(lines[0], json!({"line": "income.pad", "value": 5_000}));

    let other = h.public(&format!("{PUBLIC}?year=2025")).await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.body);
    assert_eq!(other.body["fiscal_year"], 2025);
    assert_eq!(other.body["version"]["number"], 1);
    assert_eq!(other.body["realisation"], Value::Null);
    let empty = h.public(&format!("{PUBLIC}?year=2024")).await;
    assert_eq!(empty.status, StatusCode::NOT_FOUND);
    assert_eq!(empty.code(), "apbdes_year_not_found");
    let bad = h.public(&format!("{PUBLIC}?year=abc")).await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", bad.body);
    assert_eq!(bad.field_error(), ("year", "year_invalid"));
}

#[sqlx::test]
async fn public_apbdes_before_setup_is_404(pool: PgPool) {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;
    let app = pranata::app(common::test_state(pool));
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("{PUBLIC}?year=abc"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["code"], "village_not_initialized");
}

#[sqlx::test]
async fn a_correction_keeps_the_version_order(pool: PgPool) {
    let h = Harness::new(pool).await;
    let first = h.created_version(2026, "2026-01-10", 100).await;
    let second = h.created_version(2026, "2026-06-01", 100).await;
    let correct = |version: &Value, date: &str| {
        let id = version["id"].as_str().unwrap().to_owned();
        let body = json!({
            "adopted_on": date,
            "amounts": amounts(100),
            "updated_at": version["updated_at"],
        });
        (format!("{ADMIN}/versions/{id}"), body)
    };
    let (uri, body) = correct(&first, "2026-07-01");
    let late = h.apbdes(Method::PUT, &uri, Some(body)).await;
    assert_eq!(
        late.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        late.body
    );
    assert_eq!(late.field_error(), ("adopted_on", "adopted_after_next"));
    let (uri, body) = correct(&second, "2026-01-09");
    let early = h.apbdes(Method::PUT, &uri, Some(body)).await;
    assert_eq!(
        early.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        early.body
    );
    assert_eq!(
        early.field_error(),
        ("adopted_on", "adopted_before_previous")
    );
    // The neighbours' own dates are still allowed.
    let (uri, body) = correct(&first, "2026-06-01");
    let ok = h.apbdes(Method::PUT, &uri, Some(body)).await;
    assert_eq!(ok.status, StatusCode::OK, "{}", ok.body);
    let (uri, body) = correct(&second, "2026-06-01");
    let same = h.apbdes(Method::PUT, &uri, Some(body)).await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
}

#[sqlx::test]
async fn every_line_is_stored_in_its_own_column(pool: PgPool) {
    let h = Harness::new(pool).await;
    // A different amount on every line, so a swapped column shows.
    let distinct = json!({
        "income": {"pad": 1, "dana_desa": 2, "tax_share": 3, "add": 4,
                   "province_aid": 5, "regency_aid": 6, "other": 7},
        "spending": {"governance": 8, "development": 9, "community": 10,
                     "empowerment": 11, "emergency": 12},
        "financing": {"receipts": 13, "expenditures": 14},
    });
    let created = h
        .apbdes(
            Method::POST,
            &format!("{ADMIN}/2026/versions"),
            Some(json!({"adopted_on": "2026-01-10", "amounts": distinct})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let saved = h
        .apbdes(
            Method::PUT,
            &format!("{ADMIN}/2026/realisations/1"),
            Some(json!({"amounts": distinct, "updated_at": null})),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let year = h.year(2026).await;
    assert_eq!(year["versions"][0]["amounts"], distinct);
    assert_eq!(year["realisations"][0]["amounts"], distinct);
    // Rewriting both with the lines reversed moves every line.
    let reversed = json!({
        "income": {"pad": 14, "dana_desa": 13, "tax_share": 12, "add": 11,
                   "province_aid": 10, "regency_aid": 9, "other": 8},
        "spending": {"governance": 7, "development": 6, "community": 5,
                     "empowerment": 4, "emergency": 3},
        "financing": {"receipts": 2, "expenditures": 1},
    });
    let id = year["versions"][0]["id"].as_str().unwrap();
    let put = h
        .apbdes(
            Method::PUT,
            &format!("{ADMIN}/versions/{id}"),
            Some(json!({
                "adopted_on": "2026-01-10",
                "amounts": reversed,
                "updated_at": year["versions"][0]["updated_at"],
            })),
        )
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let put_real = h
        .apbdes(
            Method::PUT,
            &format!("{ADMIN}/2026/realisations/1"),
            Some(json!({
                "amounts": reversed,
                "updated_at": year["realisations"][0]["updated_at"],
            })),
        )
        .await;
    assert_eq!(put_real.status, StatusCode::OK, "{}", put_real.body);
    let year = h.year(2026).await;
    assert_eq!(year["versions"][0]["amounts"], reversed);
    assert_eq!(year["realisations"][0]["amounts"], reversed);
}
