// Coordinates in these tests are literal data.
#![allow(clippy::unreadable_literal)]

mod common;

use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode, header},
};
use common::test_state;
use http_body_util::BodyExt;
use pranata::{
    auth,
    region_codes::VillageCode,
    village::{self, SetupChoices},
};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use uuid::Uuid;

const PASSWORD: &str = "correct horse battery";

struct Reply {
    status: StatusCode,
    body: Value,
}

impl Reply {
    fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }

    fn id(&self) -> String {
        self.body["id"].as_str().unwrap().to_owned()
    }
}

struct Session {
    cookie: String,
    csrf: String,
}

struct Harness {
    pool: PgPool,
    app: Router,
    admin: Session,
}

impl Harness {
    async fn new(pool: PgPool) -> Self {
        let state = test_state(pool.clone());
        village::init(
            &pool,
            &VillageCode::parse("14.05.03.2002").unwrap(),
            &SetupChoices::default(),
            None,
        )
        .await
        .unwrap();
        let app = pranata::app(state);
        let role = common::administrator_role(&pool).await;
        add_user(&pool, "budi", role.0).await;
        let admin = login(&app, "budi").await;
        Self { pool, app, admin }
    }

    async fn raw(
        &self,
        session: &Session,
        method: Method,
        uri: &str,
        body: Option<Vec<u8>>,
    ) -> Reply {
        let mut request = Request::builder()
            .method(method.clone())
            .uri(uri)
            .header(header::COOKIE, &session.cookie);
        if method != Method::GET {
            request = request.header("x-csrf-token", &session.csrf);
        }
        let body = match body {
            Some(body) => {
                request = request.header(header::CONTENT_TYPE, "application/json");
                Body::from(body)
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
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn call(
        &self,
        session: &Session,
        method: Method,
        uri: &str,
        body: Option<Value>,
    ) -> Reply {
        self.raw(
            session,
            method,
            uri,
            body.map(|b| b.to_string().into_bytes()),
        )
        .await
    }

    async fn send(&self, method: Method, uri: &str, body: Option<Value>) -> Reply {
        self.call(&self.admin, method, uri, body).await
    }

    async fn map(&self) -> Reply {
        let reply = self.send(Method::GET, "/api/admin/village/map", None).await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply
    }

    async fn put_map(&self, body: Value) -> Reply {
        self.send(Method::PUT, "/api/admin/village/map", Some(body))
            .await
    }

    async fn put_boundary(&self, body: Vec<u8>) -> Reply {
        self.raw(
            &self.admin,
            Method::PUT,
            "/api/admin/village/boundary",
            Some(body),
        )
        .await
    }

    async fn public_map(&self) -> Reply {
        let reply = self
            .call(&anonymous(), Method::GET, "/api/public/village/map", None)
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        reply
    }

    async fn landmark(&self, name: &str) -> Value {
        let reply = self
            .send(
                Method::POST,
                "/api/admin/landmarks",
                Some(json!({"name": name, "category": "worship", "latitude": -0.45, "longitude": 101.65})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.body
    }

    async fn hamlet(&self, name: &str) -> String {
        let reply = self
            .send(
                Method::POST,
                "/api/admin/region/hamlets",
                Some(json!({"name": name})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }

    async fn child(&self, parent: &str, number: i64) -> String {
        let reply = self
            .send(
                Method::POST,
                &format!("/api/admin/region/units/{parent}/children"),
                Some(json!({"number": number})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::CREATED, "{}", reply.body);
        reply.id()
    }
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn anonymous() -> Session {
    Session {
        cookie: String::new(),
        csrf: String::new(),
    }
}

fn map_body(updated_at: &Value) -> Value {
    json!({
        "office": {"latitude": -0.123456, "longitude": 101.654321},
        "facts": {
            "area_m2": 12_500_000,
            "elevation_m": 35,
            "district_office_distance_m": 4200,
            "borders": {
                "north": "Desa Utara",
                "east": "Sungai Kampar",
                "south": "Desa Selatan",
                "west": "Hutan Lindung"
            }
        },
        "updated_at": updated_at,
    })
}

async fn purge_jobs(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM jobs WHERE kind = 'purge_public_cache'"#)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn audits(pool: &PgPool, object_type: &str) -> Vec<(String, String, Value)> {
    sqlx::query!(
        r#"SELECT action, summary, changes AS "changes!" FROM audit_entries
           WHERE object_type = $1 ORDER BY id"#,
        object_type
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.action, row.summary, row.changes))
    .collect()
}

fn sqlstate(err: &sqlx::Error) -> Option<String> {
    err.as_database_error()
        .and_then(sqlx::error::DatabaseError::code)
        .map(std::borrow::Cow::into_owned)
}

#[sqlx::test]
async fn map_round_trip_with_audit(pool: PgPool) {
    let h = Harness::new(pool).await;
    let empty = h.map().await;
    assert_eq!(empty.body["office"], Value::Null);
    assert_eq!(empty.body["boundary"], Value::Null);
    assert_eq!(empty.body["landmarks"], json!([]));
    assert_eq!(empty.body["facts"]["area_m2"], Value::Null);
    assert_eq!(empty.body["facts"]["borders"]["north"], Value::Null);
    assert_eq!(empty.body["tile"]["max_zoom"], 19);

    let body = map_body(&empty.body["updated_at"]);
    let put = h.put_map(body.clone()).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    let again = h.map().await;
    assert_eq!(again.body, put.body);
    assert_eq!(again.body["office"], body["office"]);
    assert_eq!(again.body["facts"], body["facts"]);
    assert_ne!(again.body["updated_at"], empty.body["updated_at"]);

    let entries = audits(&h.pool, "village").await;
    let updates: Vec<_> = entries
        .iter()
        .filter(|(action, summary, _)| action == "update" && summary == "Village map updated")
        .collect();
    assert_eq!(updates.len(), 1, "{entries:?}");
    let changed: Vec<&str> = updates[0]
        .2
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["field"].as_str().unwrap())
        .collect();
    assert_eq!(changed, ["facts", "office"]);
    assert_eq!(purge_jobs(&h.pool).await, 1);

    // Clearing everything is allowed.
    let clear = h
        .put_map(json!({
            "office": null,
            "facts": {"area_m2": null, "elevation_m": null, "district_office_distance_m": null,
                       "borders": {"north": " ", "east": null, "south": null, "west": null}},
            "updated_at": again.body["updated_at"],
        }))
        .await;
    assert_eq!(clear.status, StatusCode::OK, "{}", clear.body);
    assert_eq!(clear.body["office"], Value::Null);
    assert_eq!(clear.body["facts"]["borders"]["north"], Value::Null);
    assert_eq!(purge_jobs(&h.pool).await, 2);
}

#[sqlx::test]
async fn stale_map_is_409(pool: PgPool) {
    let h = Harness::new(pool).await;
    let current = h.map().await;
    let body = map_body(&current.body["updated_at"]);
    assert_eq!(h.put_map(body.clone()).await.status, StatusCode::OK);
    let stale = h.put_map(body).await;
    assert_eq!(stale.status, StatusCode::CONFLICT);
    assert_eq!(stale.code(), "stale_write");
    assert_eq!(purge_jobs(&h.pool).await, 1);
}

#[sqlx::test]
async fn office_outside_indonesia_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let current = h.map().await;
    let mut body = map_body(&current.body["updated_at"]);
    body["office"] = json!({"latitude": 40.0, "longitude": 101.654321});
    let reply = h.put_map(body).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        reply.body["errors"],
        json!([{"field": "office", "code": "outside_indonesia"}])
    );
    assert_eq!(h.map().await.body["office"], Value::Null);
    assert_eq!(purge_jobs(&h.pool).await, 0);
}

#[sqlx::test]
async fn fact_limits_are_invalid(pool: PgPool) {
    let h = Harness::new(pool).await;
    let current = h.map().await;
    for (field, value) in [
        ("area_m2", json!(0)),
        ("elevation_m", json!(5001)),
        ("elevation_m", json!(-101)),
        ("district_office_distance_m", json!(-1)),
    ] {
        let mut body = map_body(&current.body["updated_at"]);
        body["facts"][field] = value.clone();
        let reply = h.put_map(body).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{field}");
        assert_eq!(
            reply.body["errors"],
            json!([{"field": field, "code": "invalid"}]),
            "{field} {value}"
        );
    }
    let mut body = map_body(&current.body["updated_at"]);
    body["facts"]["elevation_m"] = json!(-100);
    body["facts"]["borders"]["west"] = json!("x".repeat(201));
    let long = h.put_map(body).await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(long.body["errors"][0]["field"], "borders.west");
    assert_eq!(long.body["errors"][0]["code"], "text_too_long");
}

#[sqlx::test]
async fn projected_boundary_is_rejected(pool: PgPool) {
    let h = Harness::new(pool).await;
    let reply = h.put_boundary(fixture("boundary-utm.geojson")).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.code(), "outside_indonesia");
    assert_eq!(h.map().await.body["boundary"], Value::Null);
    assert_eq!(purge_jobs(&h.pool).await, 0);
}

#[sqlx::test]
async fn non_geojson_boundary_is_rejected(pool: PgPool) {
    let h = Harness::new(pool).await;
    let kml = br#"<?xml version="1.0"?><kml><Placemark/></kml>"#.to_vec();
    let reply = h.put_boundary(kml).await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.code(), "invalid_json");
    for body in [
        json!({"type": "Point", "coordinates": [101, 0]}),
        json!({"type": "Polygon", "coordinates": [[[101.0, 0.0], [101.1, 0.0], [101.1, 0.1], [101.0, 0.1]]]}),
    ] {
        let reply = h.put_boundary(body.to_string().into_bytes()).await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        assert_eq!(reply.code(), "boundary_invalid");
    }
    let complex: Vec<Value> = (0..50_001).map(|_| json!([101.0, 0.1])).collect();
    let too_complex = json!({"type": "Polygon", "coordinates": [complex]});
    let reply = h.put_boundary(too_complex.to_string().into_bytes()).await;
    assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(reply.code(), "boundary_too_complex");
    assert_eq!(h.map().await.body["boundary"], Value::Null);
}

#[sqlx::test]
async fn oversized_boundary_answers_413(pool: PgPool) {
    let h = Harness::new(pool).await;
    let padding = " ".repeat(6 * 1024 * 1024);
    let body = format!(r#"{{"type":"Point","coordinates":[101,0]}}{padding}"#).into_bytes();
    let reply = h.put_boundary(body).await;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(reply.code(), "file_too_large");
    assert_eq!(h.map().await.body["boundary"], Value::Null);
    assert_eq!(purge_jobs(&h.pool).await, 0);
}

#[sqlx::test]
async fn a_three_megabyte_boundary_is_accepted(pool: PgPool) {
    let h = Harness::new(pool).await;
    // Between the default 2 MB body limit and the boundary route's 5 MB one.
    let padding = " ".repeat(3 * 1024 * 1024);
    let polygon = String::from_utf8(fixture("boundary-polygon.geojson")).unwrap();
    let body = polygon
        .replacen('{', &format!("{{{padding}"), 1)
        .into_bytes();
    assert!(body.len() > 3 * 1024 * 1024);
    let reply = h.put_boundary(body).await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
    assert_eq!(reply.body["boundary"]["type"], "Polygon");
    assert_eq!(h.map().await.body["boundary"], reply.body["boundary"]);
}

#[sqlx::test]
async fn boundary_replace_and_remove(pool: PgPool) {
    let h = Harness::new(pool).await;
    let polygon = h.put_boundary(fixture("boundary-polygon.geojson")).await;
    assert_eq!(polygon.status, StatusCode::OK, "{}", polygon.body);
    assert_eq!(polygon.body["boundary"]["type"], "Polygon");

    let put = h
        .put_boundary(fixture("boundary-multipolygon.geojson"))
        .await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);
    assert_eq!(put.body["boundary"]["type"], "MultiPolygon");
    assert_eq!(h.map().await.body["boundary"], put.body["boundary"]);
    let public = h.public_map().await;
    assert_eq!(public.body["boundary"], put.body["boundary"]);

    let collection = h
        .put_boundary(fixture("boundary-feature-collection.geojson"))
        .await;
    assert_eq!(collection.status, StatusCode::OK, "{}", collection.body);
    assert_eq!(
        collection.body["boundary"]["coordinates"][0][0],
        json!([101.600001, -0.500001])
    );

    let delete = h
        .send(Method::DELETE, "/api/admin/village/boundary", None)
        .await;
    assert_eq!(delete.status, StatusCode::NO_CONTENT);
    assert_eq!(h.map().await.body["boundary"], Value::Null);
    assert_eq!(h.public_map().await.body["boundary"], Value::Null);

    let entries = audits(&h.pool, "village").await;
    let boundary: Vec<_> = entries
        .iter()
        .filter(|(_, summary, _)| summary.starts_with("Village boundary"))
        .collect();
    assert_eq!(boundary.len(), 4, "{entries:?}");
    assert_eq!(boundary[3].1, "Village boundary removed");
    assert_eq!(boundary[0].1, "Village boundary replaced");
    assert_eq!(
        boundary[1].2,
        json!([{"field": "boundary_positions", "before": 5, "after": 9}])
    );
    assert_eq!(
        boundary[3].2,
        json!([{"field": "boundary_positions", "before": 4, "after": 0}])
    );
    for (_, _, changes) in &boundary {
        let text = changes.to_string();
        assert!(
            !text.contains("coordinates") && !text.contains("101."),
            "{text}"
        );
    }
    assert_eq!(purge_jobs(&h.pool).await, 4);
}

#[sqlx::test]
async fn public_map_without_boundary(pool: PgPool) {
    let h = Harness::new(pool).await;
    let put = h.put_boundary(fixture("boundary-polygon.geojson")).await;
    assert_eq!(put.status, StatusCode::OK);
    let full = h.public_map().await.body;
    assert_eq!(full["boundary"]["type"], "Polygon");

    let get = async |query: &str| {
        let uri = format!("/api/public/village/map?{query}");
        h.call(&anonymous(), Method::GET, &uri, None).await
    };
    let without = get("boundary=false").await;
    assert_eq!(without.status, StatusCode::OK);
    let mut expected = full.clone();
    expected["boundary"] = Value::Null;
    assert_eq!(without.body, expected);

    // Only the exact value leaves it out; nothing else is an error.
    for query in [
        "",
        "boundary",
        "boundary=",
        "boundary=true",
        "boundary=False",
        "boundary=0",
        "boundary=%FF",
        "boundary=false&boundary=false",
        "other=false",
    ] {
        let reply = get(query).await;
        assert_eq!(reply.status, StatusCode::OK, "{query}");
        assert_eq!(reply.body, full, "{query}");
    }
    // The admin map is unaffected.
    assert_eq!(h.map().await.body["boundary"], full["boundary"]);
}

#[sqlx::test]
async fn removing_a_missing_boundary_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let delete = h
        .send(Method::DELETE, "/api/admin/village/boundary", None)
        .await;
    assert_eq!(delete.status, StatusCode::NO_CONTENT);
}

#[sqlx::test]
async fn public_map_reports_region_and_directions(pool: PgPool) {
    let h = Harness::new(pool).await;
    let before = h.public_map().await;
    assert_eq!(before.body["directions_url"], Value::Null);
    assert_eq!(before.body["office"], Value::Null);

    let current = h.map().await;
    let put = h.put_map(map_body(&current.body["updated_at"])).await;
    assert_eq!(put.status, StatusCode::OK, "{}", put.body);

    let a = h.hamlet("Kampung Baru").await;
    let b = h.hamlet("Sungai Kuning").await;
    let c = h.hamlet("Lama").await;
    let rw = h.child(&a, 1).await;
    h.child(&rw, 1).await;
    h.child(&rw, 2).await;
    let rw2 = h.child(&b, 2).await;
    h.child(&rw2, 1).await;
    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/region/units/{c}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);

    let public = h.public_map().await;
    assert!(
        public.body["directions_url"]
            .as_str()
            .unwrap()
            .ends_with("destination=-0.123456,101.654321"),
        "{}",
        public.body["directions_url"]
    );
    assert_eq!(
        public.body["directions_url"],
        "https://www.google.com/maps/dir/?api=1&destination=-0.123456,101.654321"
    );
    assert_eq!(
        public.body["office"],
        json!({"latitude": -0.123456, "longitude": 101.654321})
    );
    assert_eq!(public.body["facts"]["area_m2"], 12_500_000);
    let region = &public.body["region"];
    assert_eq!(region["hamlet_term"], "Dusun");
    assert_eq!(region["hamlets"], 2);
    assert_eq!(region["rws"], 2);
    assert_eq!(region["rts"], 3);
    assert_eq!(
        region["hamlet_list"],
        json!([{"name": "Kampung Baru", "head": null}, {"name": "Sungai Kuning", "head": null}])
    );
}

#[sqlx::test]
async fn public_map_before_setup_is_404(pool: PgPool) {
    let app = pranata::app(test_state(pool));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/public/village/map")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body["code"], "village_not_initialized");
}

#[sqlx::test]
async fn tile_follows_the_setting(pool: PgPool) {
    let h = Harness::new(pool).await;
    let osm = h.public_map().await;
    assert_eq!(
        osm.body["tile"]["url_template"],
        "https://tile.openstreetmap.org/{z}/{x}/{y}.png"
    );
    assert_eq!(
        osm.body["tile"]["attribution"],
        "© <a href=\"https://www.openstreetmap.org/copyright\">OpenStreetMap</a>"
    );
    assert_eq!(osm.body["tile"]["max_zoom"], 19);

    sqlx::query!("UPDATE village SET tile_source = 'esri_world_imagery' WHERE id = 1")
        .execute(&h.pool)
        .await
        .unwrap();
    for tile in [
        h.public_map().await.body["tile"].clone(),
        h.map().await.body["tile"].clone(),
    ] {
        assert_eq!(
            tile["url_template"],
            "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}"
        );
        assert_eq!(
            tile["attribution"],
            "Tiles © Esri — Source: Esri, Vantor, Earthstar Geographics, and the GIS User Community"
        );
        assert_eq!(tile["max_zoom"], 19);
    }
}

#[sqlx::test]
async fn landmarks_are_deactivated_never_deleted(pool: PgPool) {
    let h = Harness::new(pool).await;
    let masjid = h.landmark("Masjid Al-Ikhlas").await;
    let sekolah = h.landmark("SD Negeri 1").await;
    let id = masjid["id"].as_str().unwrap();

    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/landmarks/{id}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK, "{}", off.body);
    assert_eq!(off.body["is_active"], false);

    let admin = h.map().await;
    assert_eq!(admin.body["landmarks"].as_array().unwrap().len(), 2);
    let public = h.public_map().await;
    let names: Vec<&str> = public.body["landmarks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["SD Negeri 1"]);
    assert_eq!(public.body["landmarks"][0]["id"], sekolah["id"]);

    let on = h
        .send(
            Method::POST,
            &format!("/api/admin/landmarks/{id}/reactivate"),
            None,
        )
        .await;
    assert_eq!(on.body["is_active"], true);
    assert_eq!(
        h.public_map().await.body["landmarks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    // Runtime SQL on purpose: the statements run under `SET LOCAL ROLE`.
    for statement in ["DELETE FROM landmarks", "TRUNCATE landmarks"] {
        let mut tx = h.pool.begin().await.unwrap();
        sqlx::query("SET LOCAL ROLE pranata_app")
            .execute(&mut *tx)
            .await
            .unwrap();
        let err = sqlx::query(statement).execute(&mut *tx).await.unwrap_err();
        assert_eq!(sqlstate(&err).as_deref(), Some("42501"), "{statement}");
    }
    let delete = h
        .send(Method::DELETE, &format!("/api/admin/landmarks/{id}"), None)
        .await;
    assert_eq!(delete.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[sqlx::test]
async fn landmark_writes_are_audited_and_purge(pool: PgPool) {
    let h = Harness::new(pool).await;
    let created = h.landmark("Puskesmas").await;
    assert_eq!(created["category"], "worship");
    assert_eq!(created["is_active"], true);
    let id = created["id"].as_str().unwrap();
    assert_eq!(purge_jobs(&h.pool).await, 1);

    let patch = h
        .send(
            Method::PATCH,
            &format!("/api/admin/landmarks/{id}"),
            Some(json!({"name": "  Puskesmas Pembantu ", "category": "health", "latitude": -0.46})),
        )
        .await;
    assert_eq!(patch.status, StatusCode::OK, "{}", patch.body);
    assert_eq!(patch.body["name"], "Puskesmas Pembantu");
    assert_eq!(patch.body["category"], "health");
    assert_eq!(patch.body["latitude"], -0.46);
    assert_eq!(patch.body["longitude"], 101.65);
    assert_eq!(purge_jobs(&h.pool).await, 2);

    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/landmarks/{id}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    assert_eq!(purge_jobs(&h.pool).await, 3);
    let on = h
        .send(
            Method::POST,
            &format!("/api/admin/landmarks/{id}/reactivate"),
            None,
        )
        .await;
    assert_eq!(on.status, StatusCode::OK);
    assert_eq!(purge_jobs(&h.pool).await, 4);

    let entries = audits(&h.pool, "landmark").await;
    let actions: Vec<&str> = entries.iter().map(|(a, _, _)| a.as_str()).collect();
    assert_eq!(actions, ["create", "update", "deactivate", "reactivate"]);
    assert_eq!(entries[1].2.as_array().unwrap().len(), 3);
    assert_eq!(entries[2].1, "Deactivated landmark Puskesmas Pembantu");
    assert_eq!(entries[3].1, "Reactivated landmark Puskesmas Pembantu");
}

#[sqlx::test]
async fn landmark_input_is_validated(pool: PgPool) {
    let h = Harness::new(pool).await;
    let existing = h.landmark("Pasar").await;
    let id = existing["id"].as_str().unwrap();
    for name in [json!(" "), json!("x".repeat(101))] {
        let reply = h
            .send(
                Method::POST,
                "/api/admin/landmarks",
                Some(json!({"name": name, "category": "market", "latitude": -0.45, "longitude": 101.65})),
            )
            .await;
        assert_eq!(reply.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(
            reply.body["errors"],
            json!([{"field": "name", "code": "name_length"}])
        );
    }
    for (latitude, longitude) in [(40.0, 101.65), (-0.45, 10.0)] {
        let create = h
            .send(
                Method::POST,
                "/api/admin/landmarks",
                Some(json!({"name": "Jauh", "category": "other", "latitude": latitude, "longitude": longitude})),
            )
            .await;
        assert_eq!(create.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(create.code(), "outside_indonesia");
        let patch = h
            .send(
                Method::PATCH,
                &format!("/api/admin/landmarks/{id}"),
                Some(json!({"latitude": latitude, "longitude": longitude})),
            )
            .await;
        assert_eq!(patch.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(patch.code(), "outside_indonesia");
    }
    let bad_category = h
        .send(
            Method::POST,
            "/api/admin/landmarks",
            Some(json!({"name": "Pasar", "category": "castle", "latitude": -0.45, "longitude": 101.65})),
        )
        .await;
    assert_eq!(bad_category.status, StatusCode::BAD_REQUEST);
    assert_eq!(h.map().await.body["landmarks"].as_array().unwrap().len(), 1);
}

#[sqlx::test]
async fn landmark_outside_the_bounding_box_is_422(pool: PgPool) {
    let h = Harness::new(pool).await;
    let kept = h.landmark("Pasar").await;
    let id = kept["id"].as_str().unwrap();
    let jobs = purge_jobs(&h.pool).await;
    // Just outside each edge of Indonesia, and the null island.
    for (latitude, longitude) in [
        (-12.5, 101.65),
        (7.5, 101.65),
        (-0.45, 93.5),
        (-0.45, 142.5),
        (0.0, 0.0),
    ] {
        let create = h
            .send(
                Method::POST,
                "/api/admin/landmarks",
                Some(json!({"name": "Jauh", "category": "other", "latitude": latitude, "longitude": longitude})),
            )
            .await;
        assert_eq!(
            create.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{latitude},{longitude}"
        );
        assert_eq!(create.code(), "outside_indonesia");
        let patch = h
            .send(
                Method::PATCH,
                &format!("/api/admin/landmarks/{id}"),
                Some(json!({"latitude": latitude, "longitude": longitude})),
            )
            .await;
        assert_eq!(
            patch.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{latitude},{longitude}"
        );
        assert_eq!(patch.code(), "outside_indonesia");
    }
    let stored = h.map().await.body["landmarks"].clone();
    assert_eq!(stored.as_array().unwrap().len(), 1);
    assert_eq!(stored[0]["latitude"], kept["latitude"]);
    assert_eq!(purge_jobs(&h.pool).await, jobs);
}

#[sqlx::test]
async fn empty_landmark_patch_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let landmark = h.landmark("Pasar").await;
    let id = landmark["id"].as_str().unwrap();
    let (entries, jobs) = (
        audits(&h.pool, "landmark").await.len(),
        purge_jobs(&h.pool).await,
    );
    for body in [
        json!({}),
        json!({"name": "  Pasar "}),
        json!({"category": "worship", "latitude": -0.45}),
    ] {
        let patch = h
            .send(
                Method::PATCH,
                &format!("/api/admin/landmarks/{id}"),
                Some(body),
            )
            .await;
        assert_eq!(patch.status, StatusCode::OK, "{}", patch.body);
        assert_eq!(patch.body, landmark);
    }
    for _ in 0..2 {
        let reply = h
            .send(
                Method::POST,
                &format!("/api/admin/landmarks/{id}/reactivate"),
                None,
            )
            .await;
        assert_eq!(reply.status, StatusCode::OK, "{}", reply.body);
        assert_eq!(reply.body, landmark);
    }
    assert_eq!(audits(&h.pool, "landmark").await.len(), entries);
    assert_eq!(purge_jobs(&h.pool).await, jobs);

    let off = h
        .send(
            Method::POST,
            &format!("/api/admin/landmarks/{id}/deactivate"),
            None,
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    let (entries, jobs) = (
        audits(&h.pool, "landmark").await.len(),
        purge_jobs(&h.pool).await,
    );
    let again = h
        .send(
            Method::POST,
            &format!("/api/admin/landmarks/{id}/deactivate"),
            None,
        )
        .await;
    assert_eq!(again.status, StatusCode::OK);
    assert_eq!(again.body["is_active"], false);
    assert_eq!(audits(&h.pool, "landmark").await.len(), entries);
    assert_eq!(purge_jobs(&h.pool).await, jobs);
}

#[sqlx::test]
async fn unchanged_map_put_is_quiet(pool: PgPool) {
    let h = Harness::new(pool).await;
    let first = h.map().await.body["updated_at"].clone();
    let saved = h.put_map(map_body(&first)).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.body);
    let (entries, jobs) = (
        audits(&h.pool, "village").await.len(),
        purge_jobs(&h.pool).await,
    );

    let again = h.put_map(map_body(&saved.body["updated_at"])).await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.body);
    assert_eq!(again.body, saved.body);
    assert_eq!(audits(&h.pool, "village").await.len(), entries);
    assert_eq!(purge_jobs(&h.pool).await, jobs);
}

#[sqlx::test]
async fn reorder_is_audited_on_the_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.landmark("A").await["id"].as_str().unwrap().to_owned();
    let b = h.landmark("B").await["id"].as_str().unwrap().to_owned();
    let ok = h
        .send(
            Method::PUT,
            "/api/admin/landmarks/order",
            Some(json!({"ids": [b, a]})),
        )
        .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);
    let entry = sqlx::query!(
        "SELECT object_type, object_id, summary FROM audit_entries
         WHERE action = 'update' AND object_id = 'order'"
    )
    .fetch_one(&h.pool)
    .await
    .unwrap();
    assert_eq!(entry.object_type, "landmark");
    assert_eq!(entry.object_id, "order");
    assert_eq!(entry.summary, "Landmarks reordered");
}

#[sqlx::test]
async fn unknown_landmark_is_404(pool: PgPool) {
    let h = Harness::new(pool).await;
    let missing = Uuid::new_v4();
    for (method, suffix, body) in [
        (Method::PATCH, "", Some(json!({"name": "A"}))),
        (Method::POST, "/deactivate", None),
        (Method::POST, "/reactivate", None),
    ] {
        let reply = h
            .send(
                method,
                &format!("/api/admin/landmarks/{missing}{suffix}"),
                body,
            )
            .await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{suffix}");
        assert_eq!(reply.code(), "landmark_not_found");
    }
    let malformed = h
        .send(Method::POST, "/api/admin/landmarks/nope/deactivate", None)
        .await;
    assert_eq!(malformed.code(), "landmark_not_found");
}

#[sqlx::test]
async fn landmarks_are_reordered_as_a_whole_list(pool: PgPool) {
    let h = Harness::new(pool).await;
    let a = h.landmark("A").await["id"].as_str().unwrap().to_owned();
    let b = h.landmark("B").await["id"].as_str().unwrap().to_owned();
    let c = h.landmark("C").await["id"].as_str().unwrap().to_owned();
    h.send(
        Method::POST,
        &format!("/api/admin/landmarks/{b}/deactivate"),
        None,
    )
    .await;
    let names = |reply: &Reply| -> Vec<String> {
        reply.body["landmarks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&h.map().await), ["A", "B", "C"]);

    let reorder = h
        .send(
            Method::PUT,
            "/api/admin/landmarks/order",
            Some(json!({"ids": [c, a, b]})),
        )
        .await;
    assert_eq!(reorder.status, StatusCode::NO_CONTENT);
    assert_eq!(names(&h.map().await), ["C", "A", "B"]);
    assert_eq!(names(&h.public_map().await), ["C", "A"]);

    let mismatch = h
        .send(
            Method::PUT,
            "/api/admin/landmarks/order",
            Some(json!({"ids": [c, a]})),
        )
        .await;
    assert_eq!(mismatch.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(mismatch.code(), "order_mismatch");
    assert_eq!(names(&h.map().await), ["C", "A", "B"]);
}

#[sqlx::test]
async fn map_routes_need_village_manage(pool: PgPool) {
    let h = Harness::new(pool).await;
    let landmark = h.landmark("Pasar").await;
    let id = landmark["id"].as_str().unwrap();
    let current = h.map().await;
    let role = sqlx::query_scalar!("INSERT INTO roles (name) VALUES ('Staf') RETURNING id")
        .fetch_one(&h.pool)
        .await
        .unwrap();
    add_user(&h.pool, "staf", role).await;
    let staff = login(&h.app, "staf").await;
    let geometry: Value = serde_json::from_slice(&fixture("boundary-polygon.geojson")).unwrap();
    let routes = [
        (Method::GET, "/api/admin/village/map".to_owned(), None),
        (
            Method::PUT,
            "/api/admin/village/map".to_owned(),
            Some(map_body(&current.body["updated_at"])),
        ),
        (
            Method::PUT,
            "/api/admin/village/boundary".to_owned(),
            Some(geometry),
        ),
        (
            Method::DELETE,
            "/api/admin/village/boundary".to_owned(),
            None,
        ),
        (
            Method::POST,
            "/api/admin/landmarks".to_owned(),
            Some(json!({"name": "X", "category": "other", "latitude": -0.4, "longitude": 101.6})),
        ),
        (
            Method::PATCH,
            format!("/api/admin/landmarks/{id}"),
            Some(json!({"name": "Y"})),
        ),
        (
            Method::POST,
            format!("/api/admin/landmarks/{id}/deactivate"),
            None,
        ),
        (
            Method::POST,
            format!("/api/admin/landmarks/{id}/reactivate"),
            None,
        ),
        (
            Method::PUT,
            "/api/admin/landmarks/order".to_owned(),
            Some(json!({"ids": [id]})),
        ),
    ];
    for (method, uri, body) in routes {
        let reply = h.call(&staff, method.clone(), &uri, body.clone()).await;
        assert_eq!(reply.status, StatusCode::FORBIDDEN, "{method} {uri}");
        assert_eq!(reply.code(), "permission_denied");
        let reply = h.call(&anonymous(), method.clone(), &uri, body).await;
        assert_eq!(reply.status, StatusCode::UNAUTHORIZED, "{method} {uri}");
    }
    assert_eq!(h.map().await.body["landmarks"][0]["name"], "Pasar");
}

async fn add_user(pool: &PgPool, username: &str, role: Uuid) {
    let hash = auth::password::hash_password(PASSWORD).unwrap();
    sqlx::query!(
        "INSERT INTO users (username, display_name, password_hash, role_id)
         VALUES ($1, $1, $2, $3)",
        username,
        hash,
        role
    )
    .execute(pool)
    .await
    .unwrap();
}

async fn login(app: &Router, username: &str) -> Session {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/api/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"username": username, "password": PASSWORD}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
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
    Session { cookie, csrf }
}
