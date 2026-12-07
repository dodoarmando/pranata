mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use content_harness::{CONTENT, Harness, doc};
use pranata::{ApiError, content::pages, ids::ContentId};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const PAGES: &str = "/api/admin/pages";
const PUBLIC: &str = "/api/public/pages";

fn page(title: &str, menu: &str) -> Value {
    json!({"title": title, "body": doc("Isi halaman."), "parent_menu": menu})
}

impl Harness {
    /// Create a Page as the Administrator; answers it.
    async fn page(&self, title: &str, menu: &str) -> Value {
        let reply = self
            .call(&self.admin, Method::POST, PAGES, Some(page(title, menu)))
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    async fn page_published(&self, title: &str, menu: &str) -> String {
        let created = self.page(title, menu).await;
        let id = created["id"].as_str().unwrap().to_owned();
        let reply = self
            .transition(&self.admin, &id, "publish", &created["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        id
    }

    /// Run a transition on the current version of a Page; must succeed.
    async fn page_moved(&self, id: &str, action: &str) {
        let current = self.get_page(id).await;
        let reply = self
            .transition(&self.admin, id, action, &current["updated_at"])
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{action}: {}", reply.body);
    }

    async fn get_page(&self, id: &str) -> Value {
        let reply = self
            .call(&self.admin, Method::GET, &format!("{PAGES}/{id}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body
    }

    async fn reorder_pages(&self, menu: &str, ids: &[&str]) -> content_harness::Reply {
        self.call(
            &self.admin,
            Method::PUT,
            &format!("{PAGES}/order"),
            Some(json!({"parent_menu": menu, "ids": ids})),
        )
        .await
    }

    /// The titles the admin list shows for `menu`, in order.
    async fn listed(&self, menu: &str) -> Vec<String> {
        let reply = self
            .call(
                &self.admin,
                Method::GET,
                &format!("{CONTENT}?kind=page&menu={menu}"),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["title"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn navigation(&self) -> Vec<(String, String)> {
        let reply = self.public(PUBLIC).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply
            .body
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["slug"].as_str().unwrap().to_owned(),
                    item["parent_menu"].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    }
}

#[sqlx::test]
async fn page_keeps_its_address_across_menus(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.page_published("Sejarah desa", "profile").await;
    let before = h.public(&format!("{PUBLIC}/sejarah-desa")).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.body);
    assert_eq!(before.body["result"], "found");
    assert_eq!(before.body["item"]["parent_menu"], "profile");
    assert!(
        before.body["item"]["html"]
            .as_str()
            .unwrap()
            .contains("Isi halaman.")
    );

    let current = h.get_page(&id).await;
    let jobs = h.purge_jobs().await;
    let moved = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{id}"),
            Some(json!({
                "title": "Sejarah desa",
                "body": doc("Isi halaman."),
                "parent_menu": "information",
                "updated_at": current["updated_at"],
            })),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.body);
    assert_eq!(moved.body["parent_menu"], "information");
    assert_eq!(moved.body["slug"], "sejarah-desa");
    assert_eq!(h.purge_jobs().await, jobs + 1);

    // Same address, no redirect: it is found, under its new menu.
    let after = h.public(&format!("{PUBLIC}/sejarah-desa")).await;
    assert_eq!(after.body["result"], "found", "{}", after.body);
    assert_eq!(after.body["item"]["parent_menu"], "information");
    assert_eq!(
        h.navigation().await,
        [("sejarah-desa".to_owned(), "information".to_owned())]
    );
}

#[sqlx::test]
async fn a_menu_change_places_the_page_last(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.page("A", "profile").await;
    h.page("B", "profile").await;
    h.page("C", "government").await;
    assert_eq!(h.listed("profile").await, ["A", "B"]);
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{}", a["id"].as_str().unwrap()),
            Some(json!({
                "title": "A",
                "body": doc("Isi halaman."),
                "parent_menu": "government",
                "updated_at": a["updated_at"],
            })),
        )
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(h.listed("profile").await, ["B"]);
    assert_eq!(h.listed("government").await, ["C", "A"]);
}

#[sqlx::test]
async fn reorder_within_a_menu(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.page("A", "profile").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let b = h.page("B", "profile").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let c = h.page("C", "profile").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.page("Lain", "government").await;
    assert_eq!(h.listed("profile").await, ["A", "B", "C"]);

    let jobs = h.purge_jobs().await;
    let reply = h.reorder_pages("profile", &[&c, &a, &b]).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    assert_eq!(h.listed("profile").await, ["C", "A", "B"]);
    assert_eq!(h.listed("government").await, ["Lain"]);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audits("order", Some("update")).await, 1);
    let entry: (String, String) =
        sqlx::query_as("SELECT object_type, summary FROM audit_entries WHERE object_id = 'order'")
            .fetch_one(&h.pool)
            .await
            .unwrap();
    assert_eq!(entry.0, "page");
    assert_eq!(entry.1, "Pages reordered");

    // The current order again changes nothing.
    let again = h.reorder_pages("profile", &[&c, &a, &b]).await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audits("order", Some("update")).await, 1);
}

#[sqlx::test]
async fn reorder_needs_every_page_of_the_menu(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.page("A", "profile").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let b = h.page("B", "profile").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let other = h.page("Lain", "government").await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for ids in [
        vec![a.as_str()],
        vec![a.as_str(), b.as_str(), other.as_str()],
        vec![a.as_str(), a.as_str()],
    ] {
        let reply = h.reorder_pages("profile", &ids).await;
        assert_eq!(
            reply.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{}",
            reply.body
        );
        assert_eq!(reply.code(), "order_mismatch");
    }
    assert_eq!(h.listed("profile").await, ["A", "B"]);
    assert_eq!(h.audits("order", None).await, 0);
}

#[sqlx::test]
async fn reorder_needs_the_publish_permission(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let reply = h
        .call(
            &writer,
            Method::PUT,
            &format!("{PAGES}/order"),
            Some(json!({"parent_menu": "profile", "ids": []})),
        )
        .await;
    assert_eq!(reply.status, StatusCode::FORBIDDEN);
    assert_eq!(reply.code(), "permission_denied");
}

#[sqlx::test]
async fn public_navigation_lists_published_pages_in_order(pool: PgPool) {
    let h = Harness::new(pool).await;
    // Created out of menu order; only the published ones are listed.
    let info = h.page_published("Panduan", "information").await;
    let gov = h.page_published("Struktur", "government").await;
    let first = h.page_published("Sejarah", "profile").await;
    let second = h.page_published("Visi", "profile").await;
    h.page("Rahasia", "profile").await;
    assert!(!info.is_empty() && !gov.is_empty());

    assert_eq!(
        h.navigation().await,
        [
            ("sejarah".to_owned(), "profile".to_owned()),
            ("visi".to_owned(), "profile".to_owned()),
            ("struktur".to_owned(), "government".to_owned()),
            ("panduan".to_owned(), "information".to_owned()),
        ]
    );

    // Reordering includes the draft; the public list follows.
    let draft: String =
        sqlx::query_scalar("SELECT id::text FROM content_items WHERE title = 'Rahasia'")
            .fetch_one(&h.pool)
            .await
            .unwrap();
    let reply = h.reorder_pages("profile", &[&second, &draft, &first]).await;
    assert_eq!(reply.status, StatusCode::NO_CONTENT, "{}", reply.body);
    let slugs: Vec<String> = h
        .navigation()
        .await
        .into_iter()
        .map(|(slug, _)| slug)
        .collect();
    assert_eq!(slugs, ["visi", "sejarah", "struktur", "panduan"]);

    let item = &h.public(PUBLIC).await.body[0];
    assert_eq!(item["title"], "Visi");
}

#[sqlx::test]
async fn empty_page_cannot_be_published(pool: PgPool) {
    let h = Harness::new(pool).await;
    let input = json!({
        "title": "Kosong",
        "body": {"type": "doc", "content": [{"type": "paragraph"}]},
        "parent_menu": "profile",
    });
    let created = h.call(&h.admin, Method::POST, PAGES, Some(input)).await;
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
    assert_eq!(h.get_page(&id).await["status"], "draft");
    assert_eq!(h.purge_jobs().await, jobs);
}

#[sqlx::test]
async fn unknown_menu_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h
        .call(&h.admin, Method::POST, PAGES, Some(page("A", "footer")))
        .await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.field_error(), ("parent_menu", "invalid"));
    let list = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{CONTENT}?kind=page&menu=footer"),
            None,
        )
        .await;
    assert_eq!(list.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(list.field_error(), ("menu", "invalid"));
}

#[sqlx::test]
async fn edits_record_and_purge_only_when_public(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.page("Profil", "profile").await;
    let id = created["id"].as_str().unwrap().to_owned();
    let put = |title: &str, updated_at: &Value| json!({"title": title, "body": doc("Isi halaman."), "parent_menu": "profile", "updated_at": updated_at});
    let jobs = h.purge_jobs().await;
    let edited = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{id}"),
            Some(put("Profil desa", &created["updated_at"])),
        )
        .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    assert_eq!(
        h.purge_jobs().await,
        jobs,
        "a Draft edit changes nothing public"
    );
    assert_eq!(h.audits(&id, Some("update")).await, 1);

    // Unchanged: no entry, no purge.
    let same = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{id}"),
            Some(put("Profil desa", &edited.body["updated_at"])),
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(h.audits(&id, Some("update")).await, 1);

    h.page_moved(&id, "publish").await;
    let jobs = h.purge_jobs().await;
    let current = h.get_page(&id).await;
    let renamed = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{id}"),
            Some(put("Profil kita", &current["updated_at"])),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);

    // The summary of the admin list carries the menu.
    let list = h
        .call(&h.admin, Method::GET, &format!("{CONTENT}?kind=page"), None)
        .await;
    assert_eq!(list.body["items"][0]["parent_menu"], "profile");

    // A key left out is a 422.
    let partial = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{id}"),
            Some(json!({"title": "X", "body": doc("Isi."), "updated_at": renamed.body["updated_at"]})),
        )
        .await;
    // Every field is required and none is nullable: a missing key is not JSON
    // of the right shape (400), as for Announcements.
    assert_eq!(partial.status, StatusCode::BAD_REQUEST, "{}", partial.body);
}

#[sqlx::test]
async fn public_read_rechecks_the_status(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.page_published("Profil", "profile").await;
    let content_id = ContentId(Uuid::parse_str(&id).unwrap());
    assert_eq!(
        pages::public_page(&h.pool, content_id, "localhost")
            .await
            .unwrap()
            .slug,
        "profil"
    );
    h.page_moved(&id, "unpublish").await;
    assert!(matches!(
        pages::public_page(&h.pool, content_id, "localhost").await,
        Err(ApiError::NotFound("not_found"))
    ));
    sqlx::query("DELETE FROM content_items WHERE id = $1")
        .bind(content_id.0)
        .execute(&h.pool)
        .await
        .unwrap();
    assert!(matches!(
        pages::public_page(&h.pool, content_id, "localhost").await,
        Err(ApiError::NotFound("not_found"))
    ));
}

#[sqlx::test]
async fn public_pages_are_404_before_setup(pool: PgPool) {
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let app = pranata::app(common::test_state(pool));
    for uri in ["/api/public/pages", "/api/public/pages/profil"] {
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
async fn a_published_page_cannot_be_saved_without_text(pool: PgPool) {
    let h = Harness::new(pool).await;
    let id = h.page_published("Sejarah", "profile").await;
    let current = h.get_page(&id).await;
    let jobs = h.purge_jobs().await;
    let reply = h
        .call(
            &h.admin,
            Method::PUT,
            &format!("{PAGES}/{id}"),
            Some(json!({
                "title": "Sejarah",
                "body": {"type": "doc", "content": [{"type": "paragraph"}]},
                "parent_menu": "profile",
                "updated_at": current["updated_at"],
            })),
        )
        .await;
    assert_eq!(
        reply.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        reply.body
    );
    assert_eq!(reply.field_error(), ("body", "body_required"));
    assert_eq!(h.get_page(&id).await["body"], current["body"]);
    assert_eq!(h.purge_jobs().await, jobs);
}
