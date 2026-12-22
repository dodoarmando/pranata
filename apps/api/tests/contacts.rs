mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use content_harness::{CONTENT, Harness, Reply};
use pranata::content::contacts::tel_uri;
use serde_json::{Value, json};
use sqlx::PgPool;

const CONTACTS: &str = "/api/admin/important-contacts";
const CATEGORIES: &str = "/api/admin/contact-categories";
const PUBLIC: &str = "/api/public/contacts";

fn contact(title: &str, phone: &str, category: &str) -> Value {
    json!({
        "title": title,
        "phone": phone,
        "description": "Layanan 24 jam.",
        "contact_category_id": category,
    })
}

impl Harness {
    async fn contact_category(&self, name: &str) -> String {
        let reply = self
            .call(
                &self.admin,
                Method::POST,
                CATEGORIES,
                Some(json!({"name": name})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.str("id")
    }

    async fn add_contact(&self, title: &str, phone: &str, category: &str) -> Reply {
        self.call(
            &self.admin,
            Method::POST,
            CONTACTS,
            Some(contact(title, phone, category)),
        )
        .await
    }

    async fn published_contact(&self, title: &str, phone: &str, category: &str) -> String {
        let reply = self.add_contact(title, phone, category).await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        let moved = self
            .transition(
                &self.admin,
                &reply.str("id"),
                "publish",
                &reply.body["updated_at"],
            )
            .await;
        assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
        reply.str("id")
    }

    async fn public_contacts(&self) -> Value {
        let reply = self.public(PUBLIC).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }
}

#[sqlx::test]
async fn emergency_number_is_valid(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Darurat").await;
    let reply = h.add_contact("Ambulans", "113", &category).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    assert_eq!(reply.body["phone"], "113");
    assert_eq!(reply.body["status"], "draft");
    assert_eq!(reply.body["contact_category_id"], category);
    assert_eq!(h.audits(&reply.str("id"), Some("create")).await, 1);
}

#[sqlx::test]
async fn the_content_list_names_the_contact_category(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Darurat").await;
    let reply = h.add_contact("Ambulans", "113", &category).await;
    assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
    let list = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=important_contact"),
            None,
        )
        .await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(
        list.body["items"][0]["category"],
        json!({"id": category, "name": "Darurat"})
    );
}

#[sqlx::test]
async fn letters_are_phone_invalid(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Darurat").await;
    for phone in ["0761-abc", "11", "+-()", "123456789012345678901"] {
        let reply = h.add_contact("Ambulans", phone, &category).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{phone}");
        assert_eq!(reply.field_error(), ("phone", "phone_invalid"), "{phone}");
    }
}

#[sqlx::test]
async fn unknown_category_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h
        .add_contact("Ambulans", "113", &uuid::Uuid::new_v4().to_string())
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(
        reply.field_error(),
        ("contact_category_id", "contact_category_not_found")
    );
}

#[sqlx::test]
async fn public_contacts_group_by_category_order(pool: PgPool) {
    let h = Harness::new(pool).await;
    let first = h.contact_category("Darurat").await;
    let second = h.contact_category("Kesehatan").await;
    let empty = h.contact_category("Kosong").await;
    h.published_contact("Puskesmas", "0761 123 456", &second)
        .await;
    h.published_contact("Polisi", "110", &first).await;
    h.published_contact("Ambulans", "+62 (761) 113", &first)
        .await;
    // Reordering the categories reorders the groups.
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{CATEGORIES}/order"),
            Some(json!({"ids": [second, first, empty]})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let groups = h.public_contacts().await;
    let groups = groups.as_array().unwrap();
    assert_eq!(groups.len(), 2, "empty categories are left out");
    assert_eq!(
        groups[0]["category"],
        json!({"id": second, "name": "Kesehatan"})
    );
    assert_eq!(groups[0]["contacts"][0]["name"], "Puskesmas");
    assert_eq!(groups[0]["contacts"][0]["tel"], "tel:0761123456");
    assert_eq!(groups[1]["category"]["name"], "Darurat");
    let names: Vec<&str> = groups[1]["contacts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Ambulans", "Polisi"]);
    assert_eq!(groups[1]["contacts"][0]["tel"], "tel:+62761113");
    assert_eq!(groups[1]["contacts"][0]["description"], "Layanan 24 jam.");
}

#[test]
fn tel_uri_keeps_the_plus() {
    assert_eq!(tel_uri("+62 (761) 113-4"), "tel:+627611134");
    assert_eq!(tel_uri("(0761) 113"), "tel:0761113");
    assert_eq!(tel_uri("113"), "tel:113");
}

#[sqlx::test]
async fn deleting_a_used_contact_category_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    h.add_contact("Puskesmas", "0761 123 456", &category).await;
    let reply = h
        .call(
            &h.admin,
            Method::DELETE,
            &format!("{CATEGORIES}/{category}"),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::CONFLICT, "{}", reply.body);
    assert_eq!(reply.code(), "contact_category_in_use");
}

#[sqlx::test]
async fn drafts_are_not_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    let created = h.add_contact("Puskesmas", "0761 123 456", &category).await;
    assert_eq!(h.public_contacts().await, json!([]));
    let id = created.str("id");
    h.transition(&h.admin, &id, "submit", &created.body["updated_at"])
        .await;
    assert_eq!(h.public_contacts().await, json!([]), "submitted");
    let current = h
        .call(&h.admin, Method::GET, &format!("{CONTACTS}/{id}"), None)
        .await;
    let published = h
        .transition(&h.admin, &id, "publish", &current.body["updated_at"])
        .await;
    assert_eq!(published.status, StatusCode::OK, "{}", published.body);
    assert_eq!(h.public_contacts().await.as_array().unwrap().len(), 1);
    assert!(published.body["slug"].is_null(), "contacts have no Slug");
    let current = h
        .call(&h.admin, Method::GET, &format!("{CONTACTS}/{id}"), None)
        .await;
    h.transition(&h.admin, &id, "unpublish", &current.body["updated_at"])
        .await;
    assert_eq!(h.public_contacts().await, json!([]), "unpublished");
}

#[sqlx::test]
async fn list_shows_category_and_phone(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    h.add_contact("Puskesmas", "0761 123 456", &category).await;
    let reply = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=important_contact"),
            None,
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    let item = &reply.body["items"][0];
    assert_eq!(item["phone"], "0761 123 456");
    assert_eq!(
        item["category"],
        json!({"id": category, "name": "Kesehatan"})
    );
}

#[sqlx::test]
async fn put_needs_description_and_changes_only_what_differs(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    let id = h
        .published_contact("Puskesmas", "0761 123 456", &category)
        .await;
    let url = format!("{CONTACTS}/{id}");
    let current = h.call(&h.admin, Method::GET, &url, None).await.body;
    let body = |description: Option<Value>, phone: &str| {
        let mut body = json!({
            "title": "Puskesmas",
            "phone": phone,
            "contact_category_id": category,
            "updated_at": current["updated_at"],
        });
        if let Some(description) = description {
            body["description"] = description;
        }
        body
    };

    let missing = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(None, "0761 123 456")),
        )
        .await;
    assert_eq!(
        missing.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        missing.body
    );
    assert_eq!(missing.field_error(), ("description", "required"));

    let jobs = h.purge_jobs().await;
    let same = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(Some(json!("Layanan 24 jam.")), "0761 123 456")),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK, "{}", same.body);
    assert_eq!(h.purge_jobs().await, jobs, "no-op writes purge nothing");
    assert_eq!(same.body["updated_at"], current["updated_at"]);
    assert_eq!(h.audits(&id, Some("update")).await, 0, "no-op: no entry");

    let changed = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(Some(Value::Null), "0761 999")),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert!(changed.body["description"].is_null());
    assert_eq!(changed.body["phone"], "0761 999");
    assert_eq!(h.purge_jobs().await, jobs + 1, "a Published edit purges");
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
        text.contains("phone") && text.contains("description"),
        "{text}"
    );
    assert!(!text.contains("contact_category_id"), "{text}");

    let stale = h
        .call(
            &h.admin,
            Method::PUT,
            &url,
            Some(body(Some(Value::Null), "0761 1")),
        )
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.body);
    assert_eq!(stale.code(), "stale_write");
}

#[sqlx::test]
async fn writer_cannot_edit_a_published_contact(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    let id = h
        .published_contact("Puskesmas", "0761 123 456", &category)
        .await;
    let writer = h.writer().await;
    let url = format!("{CONTACTS}/{id}");
    let current = h.call(&writer, Method::GET, &url, None).await.body;
    let reply = h
        .call(
            &writer,
            Method::PUT,
            &url,
            Some(json!({
                "title": "Lain", "phone": "113", "description": null,
                "contact_category_id": category,
                "updated_at": current["updated_at"],
            })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.code(), "content_not_editable");
}

#[sqlx::test]
async fn public_contacts_are_404_before_setup(pool: PgPool) {
    let app = pranata::app(common::test_state(pool));
    let response = tower::ServiceExt::oneshot(
        app,
        axum::http::Request::builder()
            .uri(PUBLIC)
            .body(axum::body::Body::empty())
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn editing_a_draft_does_not_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    let created = h.add_contact("Puskesmas", "0761 123 456", &category).await;
    let id = created.str("id");
    let jobs = h.purge_jobs().await;
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{CONTACTS}/{id}"),
            Some(json!({
                "title": "Puskesmas Induk", "phone": "0761 123 456", "description": null,
                "contact_category_id": category,
                "updated_at": created.body["updated_at"],
            })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.audits(&id, Some("update")).await, 1);
    assert_eq!(h.purge_jobs().await, jobs, "a Draft edit purges nothing");
}

#[sqlx::test]
async fn a_role_without_content_permissions_is_403(pool: PgPool) {
    let h = Harness::new(pool).await;
    let category = h.contact_category("Kesehatan").await;
    let outsider = h.user_with("tamu", &[]).await;
    let reply = h
        .call(
            &outsider,
            Method::POST,
            CONTACTS,
            Some(contact("Puskesmas", "113", &category)),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN, "{}", reply.body);
    assert_eq!(reply.code(), "permission_denied");
}
