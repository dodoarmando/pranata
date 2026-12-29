mod common;
mod content_harness;
mod population_harness;

use axum::http::{Method, StatusCode};
use content_harness::{Harness, doc};
use population_harness::locked::Village;
use pranata::{
    access::Permission,
    audit::{self, AuditAction, FieldChange, NewAuditEntry},
    config::ResidentData,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::macros::datetime;

const DASHBOARD: &str = "/api/admin/dashboard";

impl Harness {
    async fn dashboard(&self, session: &content_harness::Session) -> Value {
        let reply = self.call(session, Method::GET, DASHBOARD, None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    /// A Submitted News Post by `session`.
    async fn submitted_news(&self, session: &content_harness::Session, title: &str) {
        let created = self.create(session, title, "Isi.").await;
        let id = created["id"].as_str().unwrap();
        self.moved(session, id, "submit").await;
    }

    /// An Announcement by `session`, submitted and published when asked.
    async fn announcement(
        &self,
        session: &content_harness::Session,
        title: &str,
        period: (&str, &str),
        publish: bool,
    ) {
        let reply = self
            .call(
                session,
                Method::POST,
                "/api/admin/announcements",
                Some(json!({
                    "title": title,
                    "body": doc("Isi."),
                    "starts_on": period.0,
                    "ends_on": period.1,
                })),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        let id = reply.body["id"].as_str().unwrap();
        let (actor, action) = if publish {
            (&self.admin, "publish")
        } else {
            (session, "submit")
        };
        let moved = self
            .transition(actor, id, action, &reply.body["updated_at"])
            .await;
        assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    }
}

#[sqlx::test]
async fn publisher_sees_pending_counts(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    h.submitted_news(&writer, "Berita satu").await;
    h.submitted_news(&writer, "Berita dua").await;
    h.announcement(&writer, "Pengumuman", ("2026-12-01", "2026-12-31"), false)
        .await;
    // A Draft does not count.
    h.create(&writer, "Draf", "Isi.").await;

    let body = h.dashboard(&h.admin).await;
    assert_eq!(body["pending_content"]["total"], 3);
    assert_eq!(
        body["pending_content"]["by_kind"],
        json!([
            {"kind": "announcement", "count": 1},
            {"kind": "news_post", "count": 2},
        ])
    );
    assert_eq!(body["my_content"], Value::Null);
}

#[sqlx::test]
async fn contributor_sees_own_counts_only(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let other = h.user_with("penulis-lain", &["content.write"]).await;
    h.submitted_news(&writer, "Diajukan").await;
    h.create(&writer, "Draf satu", "Isi.").await;
    h.create(&writer, "Draf dua", "Isi.").await;
    h.submitted_news(&other, "Milik orang lain").await;

    let body = h.dashboard(&writer).await;
    assert_eq!(body["my_content"], json!({"draft": 2, "submitted": 1}));
    assert_eq!(body["pending_content"], Value::Null);
    assert_eq!(body["incomplete_village"], Value::Null);
    assert_eq!(body["welcome_warning"], Value::Null);
    assert_eq!(body["recent_changes"], Value::Null);
    assert_eq!(body["active_users"], Value::Null);
    assert_eq!(body["ending_announcements"], json!([]));
}

#[sqlx::test]
async fn incomplete_village_lists_what_is_missing(pool: PgPool) {
    let h = Harness::new(pool).await;
    let codes = |body: &Value| -> Vec<(String, Option<String>)> {
        body["incomplete_village"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["code"].as_str().unwrap().to_owned(),
                    item["hamlet"].as_str().map(str::to_owned),
                )
            })
            .collect()
    };
    let plain = |code: &str| (code.to_owned(), None);

    let body = h.dashboard(&h.admin).await;
    assert_eq!(
        codes(&body),
        vec![
            plain("logo_missing"),
            plain("missions_missing"),
            plain("village_head_missing"),
            plain("office_location_missing"),
        ]
    );

    let reply = h
        .call(
            &h.admin,
            Method::POST,
            "/api/admin/region/hamlets",
            Some(json!({"name": "I Cikadu"})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let body = h.dashboard(&h.admin).await;
    assert_eq!(
        codes(&body).last().unwrap(),
        &(
            "hamlet_head_missing".to_owned(),
            Some("I Cikadu".to_owned())
        )
    );

    sqlx::query("UPDATE village SET office_latitude = 0.5, office_longitude = 101.5")
        .execute(&h.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE village SET missions = '[\"Melayani\"]'")
        .execute(&h.pool)
        .await
        .unwrap();
    let body = h.dashboard(&h.admin).await;
    assert_eq!(
        codes(&body),
        vec![
            plain("logo_missing"),
            plain("village_head_missing"),
            (
                "hamlet_head_missing".to_owned(),
                Some("I Cikadu".to_owned())
            ),
        ]
    );
}

#[sqlx::test]
async fn ending_announcements_within_seven_days(pool: PgPool) {
    let h = Harness::new(pool).await;
    // The fixed clock reads 2026-11-25 08:00 UTC: the afternoon of the 25th in WIB.
    let writer = h.writer().await;
    for (title, period) in [
        ("Berakhir hari ini", ("2026-11-20", "2026-11-25")),
        ("Berakhir tujuh hari", ("2026-11-20", "2026-12-02")),
        ("Masih lama", ("2026-11-20", "2026-12-03")),
        ("Sudah berakhir", ("2026-11-10", "2026-11-24")),
        ("Belum mulai", ("2026-11-26", "2026-11-27")),
    ] {
        h.announcement(&writer, title, period, true).await;
    }
    // Not Published: left out.
    h.announcement(&writer, "Diajukan", ("2026-11-20", "2026-11-28"), false)
        .await;

    let body = h.dashboard(&writer).await;
    let ending = body["ending_announcements"].as_array().unwrap();
    let seen: Vec<(&str, i64, &str)> = ending
        .iter()
        .map(|item| {
            (
                item["title"].as_str().unwrap(),
                item["days_left"].as_i64().unwrap(),
                item["ends_on"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        vec![
            ("Berakhir hari ini", 0, "2026-11-25"),
            ("Berakhir tujuh hari", 7, "2026-12-02"),
        ]
    );
}

#[sqlx::test]
async fn sections_follow_permissions(pool: PgPool) {
    let h = Harness::new(pool).await;
    let auditor = h.user_with("pemeriksa", &["audit.read"]).await;
    let body = h.dashboard(&auditor).await;
    let object = body.as_object().unwrap();
    for (key, value) in object {
        match key.as_str() {
            "village" => assert_eq!(value["code"], "14.05.03.2002"),
            "recent_changes" => assert!(value.is_array()),
            _ => assert!(value.is_null(), "{key} should be hidden: {value}"),
        }
    }
    assert!(object.len() >= 8);

    let admin = h.dashboard(&h.admin).await;
    assert_eq!(admin["active_users"]["total"], 2);
    assert_eq!(admin["active_users"]["active"], 2);
    assert!(admin["recent_changes"].as_array().unwrap().len() <= 5);
    assert_eq!(admin["welcome_warning"], "no_village_head");

    let anonymous = h.public(DASHBOARD).await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}

#[sqlx::test]
async fn recent_changes_show_personal_values_only_with_resident_read(pool: PgPool) {
    let h = population_harness::Harness::new(pool).await;
    let auditor = h.session(&[Permission::AuditRead]).await;
    let clerk = h
        .session(&[Permission::AuditRead, Permission::ResidentRead])
        .await;
    let mut conn = h.pool.acquire().await.unwrap();
    // Ahead of the sign-ins above, so that it is the newest entry.
    audit::record(
        &mut conn,
        NewAuditEntry {
            actor: None,
            action: AuditAction::Update,
            object_type: "user",
            object_id: "x".into(),
            summary: "Updated a record".into(),
            changes: vec![
                FieldChange::personal("name", json!("Sutrisno"), json!("Sutrisna")),
                FieldChange::number("nik"),
            ],
            residents: &[],
        },
    )
    .await
    .unwrap();

    let number = json!({"field": "nik", "before": null, "after": null, "hidden": true});
    let hidden = json!({"field": "name", "before": null, "after": null, "hidden": true});
    let shown =
        json!({"field": "name", "before": "Sutrisno", "after": "Sutrisna", "hidden": false});
    for (session, name) in [(&auditor, hidden), (&clerk, shown)] {
        let body = h.get(DASHBOARD, session).await.body;
        assert_eq!(body["recent_changes"][0]["changes"], json!([name, number]));
    }
}

#[sqlx::test]
async fn the_dashboard_shows_progress(pool: PgPool) {
    let h = population_harness::Harness::new(pool.clone()).await;
    let admin = h.admin().await;
    h.save(&admin, &population_harness::family(&h).await).await;

    let writer = h.session(&[Permission::ResidentWrite]).await;
    let section = h.get(DASHBOARD, &writer).await.body["population"].clone();
    assert_eq!(
        (&section["families"], &section["residents"]),
        (&json!(1), &json!(2)),
        "{section}"
    );
    assert_eq!(section["rts"].as_array().unwrap().len(), 4);
    let body = h.get(DASHBOARD, &writer).await.body;
    assert_eq!(body["population_waiting"], Value::Null);

    let reader = h.session(&[Permission::ResidentRead]).await;
    assert_eq!(
        h.get(DASHBOARD, &reader).await.body["population"],
        Value::Null
    );

    // Switched off, and switched to the other kind of data.
    for mode in [ResidentData::Off, ResidentData::Real] {
        let other = population_harness::Harness::with_mode(pool.clone(), mode).await;
        let reply = other.get(DASHBOARD, &other.admin().await).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body["population"], Value::Null, "{mode:?}");
        assert_eq!(reply.body["population_waiting"], Value::Null, "{mode:?}");
    }

    h.lock_baseline().await;
    assert_eq!(
        h.get(DASHBOARD, &writer).await.body["population"],
        Value::Null
    );
    // Nor where the lock was made with the switch then turned off.
    let off = population_harness::Harness::with_mode(pool, ResidentData::Off).await;
    let body = off.get(DASHBOARD, &off.admin().await).await.body;
    assert_eq!(body["population_waiting"], Value::Null);
}

fn waiting(months: &[&str]) -> Value {
    // Budi and Kartini have no NIK, and Kartini's Family no card number.
    json!({"months": months, "without_nik": 2, "without_card_number": 1})
}

#[sqlx::test]
async fn the_dashboard_tells_which_months_wait(pool: PgPool) {
    let mut v = Village::new(pool).await;
    let section = |body: &Value| body["population_waiting"].clone();
    // November is not over. Once locked, the progress per RT is gone.
    let body = v.h.get(DASHBOARD, &v.admin).await.body;
    assert_eq!(section(&body), waiting(&[]));
    assert_eq!(body["population"], Value::Null);

    // It is over by the Village's date, seven hours ahead of the database's.
    v.later(datetime!(2026-11-30 16:30 UTC)).await;
    let body = v.h.get(DASHBOARD, &v.admin).await.body;
    assert_eq!(section(&body), waiting(&[]));
    v.later(datetime!(2026-11-30 17:30 UTC)).await;
    let body = v.h.get(DASHBOARD, &v.admin).await.body;
    assert_eq!(section(&body), waiting(&["2026-11-01"]));

    // The earliest first; closing a month does not send it.
    v.later(datetime!(2027-01-10 02:00 UTC)).await;
    let body = v.h.get(DASHBOARD, &v.admin).await.body;
    assert_eq!(section(&body), waiting(&["2026-11-01", "2026-12-01"]));
    v.store_month().await;
    let body = v.h.get(DASHBOARD, &v.admin).await.body;
    assert_eq!(section(&body), waiting(&["2026-11-01", "2026-12-01"]));
    let sent = v.sending("2026-11", "2027-01-05").await;
    v.done("2026-11", "send", sent).await;
    let body = v.h.get(DASHBOARD, &v.admin).await.body;
    assert_eq!(section(&body), waiting(&["2026-12-01"]));

    for permission in [Permission::ResidentRead, Permission::ResidentSensitive] {
        let other = v.h.session(&[permission]).await;
        let body = v.h.get(DASHBOARD, &other).await.body;
        assert_eq!(section(&body), Value::Null, "{permission:?}");
    }
    let writer = v.h.session(&[Permission::ResidentWrite]).await;
    let body = v.h.get(DASHBOARD, &writer).await.body;
    assert_eq!(section(&body), waiting(&["2026-12-01"]));
}
