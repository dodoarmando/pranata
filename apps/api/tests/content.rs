mod common;
mod content_harness;

use axum::http::{Method, StatusCode};
use content_harness::{CONTENT, Harness, NEWS, Session, doc};
use serde_json::{Value, json};
use sqlx::PgPool;
use time::Duration;

#[sqlx::test]
async fn contributor_flow(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let jobs = h.purge_jobs().await;

    let created = h.create(&writer, "Rapat Desa", "Rapat bulanan.").await;
    assert_eq!(created["status"], "draft");
    assert_eq!(created["slug"], Value::Null);
    assert_eq!(created["can_edit"], true);
    let id = created["id"].as_str().unwrap().to_owned();

    let edited = h
        .put(
            &writer,
            &id,
            "Rapat Desa",
            "Rapat bulanan RT.",
            &created["updated_at"],
        )
        .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    let submitted = h
        .transition(&writer, &id, "submit", &edited.body["updated_at"])
        .await;
    assert_eq!(submitted.status, StatusCode::OK, "{}", submitted.body);
    assert_eq!(submitted.body["status"], "submitted");
    // Still the writer's to edit while it waits for a publisher.
    let again = h
        .put(
            &writer,
            &id,
            "Rapat Desa",
            "Rapat bulanan RW.",
            &submitted.body["updated_at"],
        )
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body["status"], "submitted");
    assert_eq!(h.purge_jobs().await, jobs, "nothing public changed yet");

    let published = h.publish(&id).await;
    assert_eq!(published["status"], "published");
    assert_eq!(published["slug"], "rapat-desa");
    assert!(published["first_published_at"].is_string());
    assert_eq!(h.audits(&id, Some("publish")).await, 1);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    let entry: (String, String) = sqlx::query_as(
        "SELECT object_type, summary FROM audit_entries WHERE object_id = $1 AND action = 'publish'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(entry.0, "news_post");
    let public = h.public("/api/public/news/rapat-desa").await;
    assert_eq!(public.status, StatusCode::OK);
    assert_eq!(public.body["result"], "found");
    assert_eq!(public.body["item"]["title"], "Rapat Desa");
}

#[sqlx::test]
async fn author_edit_after_publish_is_refused(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let created = h.create(&writer, "Rapat Desa", "Teks asli.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    let submitted = h
        .transition(&writer, &id, "submit", &created["updated_at"])
        .await;
    assert_eq!(submitted.status, StatusCode::OK);
    h.publish(&id).await;

    // The writer's form still holds the version from before the publish.
    let late = h
        .put(
            &writer,
            &id,
            "Rapat Desa",
            "Teks diubah.",
            &submitted.body["updated_at"],
        )
        .await;
    assert_eq!(late.status, StatusCode::FORBIDDEN, "{}", late.body);
    assert_eq!(late.code(), "content_not_editable");
    let stored = h.news(&h.admin, &id).await;
    assert_eq!(stored["body"], doc("Teks asli."));
    let seen_by_writer = h.news(&writer, &id).await;
    assert_eq!(seen_by_writer["can_edit"], false);
}

#[sqlx::test]
async fn publisher_edit_is_live(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Panen Raya", "Panen padi.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    let published = h.publish(&id).await;
    let jobs = h.purge_jobs().await;

    let edited = h
        .put(
            &h.admin,
            &id,
            "Panen Raya 2026",
            "Panen jagung.",
            &published["updated_at"],
        )
        .await;
    assert_eq!(edited.status, StatusCode::OK, "{}", edited.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    let public = h.public("/api/public/news/panen-raya").await;
    assert_eq!(public.body["item"]["title"], "Panen Raya 2026");
    assert!(
        public.body["item"]["html"]
            .as_str()
            .unwrap()
            .contains("Panen jagung.")
    );
    // Saving the same fields again changes nothing and purges nothing.
    let same = h
        .put(
            &h.admin,
            &id,
            "Panen Raya 2026",
            "Panen jagung.",
            &edited.body["updated_at"],
        )
        .await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(same.body["updated_at"], edited.body["updated_at"]);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audits(&id, Some("update")).await, 1);
}

#[sqlx::test]
async fn slug_stays_when_title_changes(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Rapat Desa", "Isi.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    let published = h.publish(&id).await;
    assert_eq!(published["slug"], "rapat-desa");
    let renamed = h
        .put(
            &h.admin,
            &id,
            "Musyawarah Besar",
            "Isi.",
            &published["updated_at"],
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    let jobs = h.purge_jobs().await;
    let draft = h.moved(&h.admin, &id, "unpublish").await;
    assert_eq!(draft["status"], "draft");
    assert_eq!(h.audits(&id, Some("unpublish")).await, 1);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(draft["slug"], "rapat-desa");
    assert_eq!(
        h.public("/api/public/news/rapat-desa").await.status,
        StatusCode::NOT_FOUND
    );
    let republished = h.publish(&id).await;
    assert_eq!(republished["slug"], "rapat-desa");
    assert_eq!(
        republished["first_published_at"],
        published["first_published_at"]
    );
    let public = h.public("/api/public/news/rapat-desa").await;
    assert_eq!(public.body["item"]["title"], "Musyawarah Besar");
}

#[sqlx::test]
async fn explicit_slug_change_redirects(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Rapat Desa", "Isi.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    h.publish(&id).await;
    let jobs = h.purge_jobs().await;

    let changed = h.change_slug(&id, "rapat-desa-2026").await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);
    assert_eq!(changed.body["slug"], "rapat-desa-2026");
    assert_eq!(h.purge_jobs().await, jobs + 1);
    let changes: Value = sqlx::query_scalar(
        "SELECT changes FROM audit_entries WHERE object_id = $1 AND action = 'update'",
    )
    .bind(&id)
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(
        changes,
        json!([{"field": "slug", "before": "rapat-desa", "after": "rapat-desa-2026"}])
    );
    let old = h.public("/api/public/news/rapat-desa").await;
    assert_eq!(old.status, StatusCode::OK);
    assert_eq!(
        old.body,
        json!({"result": "moved", "slug": "rapat-desa-2026"})
    );
    let new = h.public("/api/public/news/rapat-desa-2026").await;
    assert_eq!(new.body["result"], "found");

    // Taking the old address back removes its redirect.
    let back = h.change_slug(&id, "rapat-desa").await;
    assert_eq!(back.status, StatusCode::OK, "{}", back.body);
    let redirects: Vec<String> =
        sqlx::query_scalar("SELECT slug FROM slug_redirects WHERE item_id = $1::uuid")
            .bind(&id)
            .fetch_all(&h.pool)
            .await
            .unwrap();
    assert_eq!(redirects, ["rapat-desa-2026"]);
    assert_eq!(
        h.public("/api/public/news/rapat-desa").await.body["result"],
        "found"
    );
    // The same Slug again changes nothing.
    let jobs = h.purge_jobs().await;
    let same = h.change_slug(&id, "rapat-desa").await;
    assert_eq!(same.status, StatusCode::OK);
    assert_eq!(h.purge_jobs().await, jobs);

    let invalid = h.change_slug(&id, "Rapat Desa").await;
    assert_eq!(invalid.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(invalid.field_error(), ("slug", "slug_invalid"));
}

#[sqlx::test]
async fn slug_cannot_take_another_items_redirect(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.create(&h.admin, "Rapat Desa", "Isi.").await;
    let a = a["id"].as_str().unwrap().to_owned();
    h.publish(&a).await;
    assert_eq!(h.change_slug(&a, "rapat-a").await.status, StatusCode::OK);
    let b = h.create(&h.admin, "Lain", "Isi.").await;
    let b = b["id"].as_str().unwrap().to_owned();

    // Never published: its address is not fixed yet.
    let unfixed = h.change_slug(&b, "lain-lagi").await;
    assert_eq!(unfixed.status, StatusCode::CONFLICT);
    assert_eq!(unfixed.code(), "slug_not_fixed");

    h.publish(&b).await;
    for taken in ["rapat-desa", "rapat-a"] {
        let reply = h.change_slug(&b, taken).await;
        assert_eq!(reply.status, StatusCode::CONFLICT, "{taken}");
        assert_eq!(reply.code(), "slug_taken");
    }
    // A new post with the redirected title skips the redirect too.
    let c = h.create(&h.admin, "Rapat Desa", "Isi.").await;
    let published = h.publish(c["id"].as_str().unwrap()).await;
    assert_eq!(published["slug"], "rapat-desa-2");
}

#[sqlx::test]
async fn concurrent_publishes_get_distinct_slugs(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.create(&h.admin, "Rapat Desa", "Isi A.").await;
    let b = h.create(&h.admin, "Rapat Desa", "Isi B.").await;
    let (a, b) = (a["id"].as_str().unwrap(), b["id"].as_str().unwrap());
    let a_at = h.news(&h.admin, a).await["updated_at"].clone();
    let b_at = h.news(&h.admin, b).await["updated_at"].clone();

    // Hold the audit table so whichever publish takes the Slug first cannot
    // commit until the other has picked the same Slug and waits on it.
    let mut holder = h.pool.begin().await.unwrap();
    sqlx::query("LOCK TABLE audit_entries IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *holder)
        .await
        .unwrap();
    let release = async {
        common::wait_for_lock_waits(&h.pool, 2).await;
        holder.commit().await.unwrap();
    };
    let (first, second, ()) = tokio::join!(
        h.transition(&h.admin, a, "publish", &a_at),
        h.transition(&h.admin, b, "publish", &b_at),
        release,
    );
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    let mut slugs = [first.str("slug"), second.str("slug")];
    slugs.sort();
    assert_eq!(slugs, ["rapat-desa", "rapat-desa-2"]);
}

/// Wait until a request waits on another request's transaction while that
/// one waits on a table lock: the third publish has picked the second's
/// uncommitted Slug, and the second is held at the audit insert.
async fn wait_for_a_wait_on_a_held_publish(pool: &PgPool) {
    for _ in 0..500 {
        let chained: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM pg_stat_activity w
                 JOIN pg_stat_activity b ON b.pid = ANY (pg_blocking_pids(w.pid))
                 WHERE w.datname = current_database() AND w.wait_event = 'transactionid'
                   AND b.datname = current_database() AND b.wait_event = 'relation'
             )",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if chained {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the third publish never waited on the second");
}

#[sqlx::test]
async fn three_concurrent_publishes_get_distinct_slugs(pool: PgPool) {
    let h = Harness::new(pool).await;
    let mut ids = Vec::new();
    for text in ["A", "B", "C"] {
        let created = h.create(&h.admin, "Rapat Desa", text).await;
        ids.push((
            created["id"].as_str().unwrap().to_owned(),
            created["updated_at"].clone(),
        ));
    }
    // The holders and the polling get their own connections, so the app's
    // pool keeps enough for the three publishes.
    let side = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect_with((*h.pool.connect_options()).clone())
        .await
        .unwrap();
    // 1. Hold the jobs table: the first publish takes `rapat-desa` and stops
    //    at its purge job; the other two pick the same Slug and wait on it.
    let mut jobs_holder = side.begin().await.unwrap();
    sqlx::query("LOCK TABLE jobs IN SHARE ROW EXCLUSIVE MODE")
        .execute(&mut *jobs_holder)
        .await
        .unwrap();
    let control = async {
        common::wait_for_lock_waits(&side, 3).await;
        // 2. Queue a lock on the audit table behind the first publish, then
        //    let the first one commit: the lock is granted before the other
        //    two can write their audit entries.
        let mut audit_holder = side.begin().await.unwrap();
        let lock = sqlx::query("LOCK TABLE audit_entries IN SHARE ROW EXCLUSIVE MODE")
            .execute(&mut *audit_holder);
        let release_jobs = async {
            common::wait_for_lock_waits(&side, 4).await;
            jobs_holder.commit().await.unwrap();
        };
        let (locked, ()) = tokio::join!(lock, release_jobs);
        locked.unwrap();
        // 3. Both retry and pick `rapat-desa-2`: one holds it at the audit
        //    insert, the other waits on it and must pick a third time.
        wait_for_a_wait_on_a_held_publish(&side).await;
        audit_holder.commit().await.unwrap();
    };
    let (a, b, c, ()) = tokio::join!(
        h.transition(&h.admin, &ids[0].0, "publish", &ids[0].1),
        h.transition(&h.admin, &ids[1].0, "publish", &ids[1].1),
        h.transition(&h.admin, &ids[2].0, "publish", &ids[2].1),
        control,
    );
    for reply in [&a, &b, &c] {
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    }
    let mut slugs = [a.str("slug"), b.str("slug"), c.str("slug")];
    slugs.sort();
    assert_eq!(slugs, ["rapat-desa", "rapat-desa-2", "rapat-desa-3"]);
}

#[sqlx::test]
async fn deleting_published_needs_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.create(&h.admin, "Rapat Desa", "Isi.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    h.publish(&id).await;
    // Sign-in opened the Sudo window; let it close.
    h.clock.advance(Duration::minutes(11));
    let uri = format!("{CONTENT}/{id}");

    let refused = h.call(&h.admin, Method::DELETE, &uri, None).await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.body);
    assert_eq!(refused.code(), "sudo_required");
    let jobs = h.purge_jobs().await;

    let sudo = h
        .call(
            &h.admin,
            Method::POST,
            "/api/auth/sudo",
            Some(json!({"password": content_harness::PASSWORD})),
        )
        .await;
    assert_eq!(sudo.status, StatusCode::NO_CONTENT, "{}", sudo.body);
    let deleted = h.call(&h.admin, Method::DELETE, &uri, None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(h.purge_jobs().await, jobs + 1);
    assert_eq!(h.audits(&id, Some("delete")).await, 1);
    let public = h.public("/api/public/news/rapat-desa").await;
    assert_eq!(public.status, StatusCode::NOT_FOUND);
    assert_eq!(public.code(), "not_found");
    let gone = h
        .call(&h.admin, Method::GET, &format!("{NEWS}/{id}"), None)
        .await;
    assert_eq!(gone.code(), "content_not_found");
}

#[sqlx::test]
async fn deleting_a_draft_needs_no_sudo(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let mine = h.create(&writer, "Draf saya", "Isi.").await;
    let theirs = h.create(&h.admin, "Draf admin", "Isi.").await;
    h.clock.advance(Duration::minutes(11));
    let jobs = h.purge_jobs().await;

    let other = h
        .call(
            &writer,
            Method::DELETE,
            &format!("{CONTENT}/{}", theirs["id"].as_str().unwrap()),
            None,
        )
        .await;
    assert_eq!(other.status, StatusCode::FORBIDDEN);
    assert_eq!(other.code(), "content_not_editable");
    let id = mine["id"].as_str().unwrap();
    let deleted = h
        .call(&writer, Method::DELETE, &format!("{CONTENT}/{id}"), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.body);
    assert_eq!(h.audits(id, Some("delete")).await, 1);
    assert_eq!(h.purge_jobs().await, jobs, "a Draft was never public");
}

#[sqlx::test]
async fn draft_edits_do_not_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let jobs = h.purge_jobs().await;
    let created = h.create(&writer, "Draf", "Satu.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    let edited = h
        .put(&writer, &id, "Draf", "Dua.", &created["updated_at"])
        .await;
    assert_eq!(edited.status, StatusCode::OK);
    // An unchanged save records nothing.
    let same = h
        .put(&writer, &id, "Draf", "Dua.", &edited.body["updated_at"])
        .await;
    assert_eq!(same.status, StatusCode::OK);
    h.moved(&writer, &id, "submit").await;
    h.moved(&writer, &id, "withdraw").await;
    assert_eq!(h.purge_jobs().await, jobs);
    let actions: Vec<String> =
        sqlx::query_scalar("SELECT action FROM audit_entries WHERE object_id = $1 ORDER BY at, id")
            .bind(&id)
            .fetch_all(&h.pool)
            .await
            .unwrap();
    assert_eq!(actions, ["create", "update", "submit", "withdraw"]);
}

#[sqlx::test]
async fn stale_transition_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    let created = h.create(&writer, "Draf", "Satu.").await;
    let id = created["id"].as_str().unwrap().to_owned();
    let edited = h
        .put(&writer, &id, "Draf", "Dua.", &created["updated_at"])
        .await;
    assert_eq!(edited.status, StatusCode::OK);
    let stale = h
        .transition(&writer, &id, "submit", &created["updated_at"])
        .await;
    assert_eq!(stale.status, StatusCode::CONFLICT, "{}", stale.body);
    assert_eq!(stale.code(), "stale_write");
    let stale_put = h
        .put(&writer, &id, "Draf", "Tiga.", &created["updated_at"])
        .await;
    assert_eq!(stale_put.code(), "stale_write");
    // A wrong status is reported as such.
    let wrong = h
        .transition(&writer, &id, "withdraw", &edited.body["updated_at"])
        .await;
    assert_eq!(wrong.status, StatusCode::CONFLICT);
    assert_eq!(wrong.code(), "invalid_transition");
}

async fn list(h: &Harness, session: &Session, query: &str) -> Value {
    let reply = h
        .call(session, Method::GET, &format!("{CONTENT}?{query}"), None)
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{query}: {}", reply.body);
    reply.body
}

fn titles(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["title"].as_str().unwrap())
        .collect()
}

#[sqlx::test]
async fn list_counts_and_filters(pool: PgPool) {
    let h = Harness::new(pool).await;
    let writer = h.writer().await;
    h.create(&writer, "Rapat Desa", "Isi.").await;
    let panen = h.create(&writer, "Panen Raya", "Isi.").await;
    h.moved(&writer, panen["id"].as_str().unwrap(), "submit")
        .await;
    let karang = h.create(&h.admin, "RAPAT Karang Taruna", "Isi.").await;
    h.publish(karang["id"].as_str().unwrap()).await;

    let all = list(&h, &writer, "kind=news_post").await;
    assert_eq!(all["total"], 3);
    assert_eq!(
        all["counts"],
        json!({"draft": 1, "submitted": 1, "published": 1})
    );
    // Newest change first.
    assert_eq!(
        titles(&all),
        ["RAPAT Karang Taruna", "Panen Raya", "Rapat Desa"]
    );
    assert_eq!(all["items"][0]["can_edit"], false);
    assert_eq!(all["items"][0]["category"]["name"], "Umum");
    assert_eq!(all["items"][0]["author"]["display_name"], "budi");
    assert_eq!(all["items"][1]["can_edit"], true);

    let mine = list(&h, &writer, "kind=news_post&mine=true").await;
    assert_eq!(mine["total"], 2);
    assert_eq!(titles(&mine), ["Panen Raya", "Rapat Desa"]);

    let rapat = list(&h, &writer, "kind=news_post&q=rapat").await;
    assert_eq!(rapat["total"], 2);
    assert_eq!(
        rapat["counts"],
        json!({"draft": 1, "submitted": 0, "published": 1})
    );

    let submitted = list(&h, &writer, "kind=news_post&status=submitted").await;
    assert_eq!(titles(&submitted), ["Panen Raya"]);
    assert_eq!(submitted["counts"]["draft"], 1);

    let other_kind = list(&h, &writer, "kind=announcement").await;
    assert_eq!(other_kind["total"], 0);

    for (query, field) in [
        ("", "kind"),
        ("kind=blog", "kind"),
        ("kind=news_post&status=done", "status"),
        ("kind=news_post&page=0", "page"),
        ("kind=news_post&mine=yes", "mine"),
    ] {
        let reply = h
            .call(&writer, Method::GET, &format!("{CONTENT}?{query}"), None)
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{query}");
        assert_eq!(reply.field_error().0, field, "{query}");
    }
}

#[sqlx::test]
async fn content_routes_need_a_content_permission(pool: PgPool) {
    let h = Harness::new(pool).await;
    let staff = h.user_with("staf", &["village.manage"]).await;
    let writer = h.writer().await;
    let created = h.create(&h.admin, "Rapat Desa", "Isi.").await;
    let id = created["id"].as_str().unwrap();
    let at = &created["updated_at"];
    let transition = json!({"updated_at": at});
    let attempts = [
        (Method::GET, format!("{CONTENT}?kind=news_post"), None),
        (
            Method::POST,
            format!("{CONTENT}/{id}/submit"),
            Some(transition.clone()),
        ),
        (
            Method::POST,
            format!("{CONTENT}/{id}/withdraw"),
            Some(transition.clone()),
        ),
        (
            Method::POST,
            format!("{CONTENT}/{id}/publish"),
            Some(transition.clone()),
        ),
        (
            Method::POST,
            format!("{CONTENT}/{id}/unpublish"),
            Some(transition.clone()),
        ),
        (Method::DELETE, format!("{CONTENT}/{id}"), None),
        (
            Method::PUT,
            format!("{CONTENT}/{id}/slug"),
            Some(json!({"slug": "x", "updated_at": at})),
        ),
        (
            Method::POST,
            NEWS.to_owned(),
            Some(content_harness::post("A", "B")),
        ),
        (Method::GET, format!("{NEWS}/{id}"), None),
    ];
    for (method, uri, body) in attempts {
        let reply = h.call(&staff, method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied", "{method} {uri}");
    }
    // Publishing and address changes need content.publish.
    for (method, uri, body) in [
        (
            Method::POST,
            format!("{CONTENT}/{id}/publish"),
            json!({"updated_at": at}),
        ),
        (
            Method::PUT,
            format!("{CONTENT}/{id}/slug"),
            json!({"slug": "x", "updated_at": at}),
        ),
    ] {
        let reply = h.call(&writer, method.clone(), &uri, Some(body)).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
    }
    let missing = h
        .call(
            &h.admin,
            Method::GET,
            &format!("{NEWS}/{}", uuid::Uuid::new_v4()),
            None,
        )
        .await;
    assert_eq!(missing.code(), "content_not_found");
}

/// PostgreSQL refuses a NUL in a text; no Slug has one, so it is not found.
#[sqlx::test]
async fn a_slug_with_a_nul_is_404(pool: PgPool) {
    let h = Harness::new(pool).await;
    for path in ["news", "pages", "announcements", "events", "albums"] {
        let reply = h.public(&format!("/api/public/{path}/a%00")).await;
        assert_eq!(
            reply.status,
            StatusCode::NOT_FOUND,
            "{path}: {}",
            reply.body
        );
        assert_eq!(reply.body["code"], "not_found", "{path}");
    }
}
