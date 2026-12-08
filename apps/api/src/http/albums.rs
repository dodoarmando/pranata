//! Album routes: the editor's create, read and update, the photo operations,
//! and the public list, detail and sign-in photos. Moving an Album between
//! statuses, deleting it and changing its address are the shared routes of
//! [`super::content`].

use axum::{
    Json,
    extract::{Path, Query, State, rejection::PathRejection, rejection::QueryRejection},
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::IntoParams;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    auth::CurrentUser,
    content::{
        self,
        albums::{
            self, Album, AlbumUpdate, NewAlbum, NewAlbumPhotos, PhotoCaption, PhotoOrder,
            PublicAlbumLookup, PublicAlbumPage, SignInPhoto,
        },
        workflow::Actor,
    },
    error::Problem,
    http::{
        content::{CONTENT, content_id},
        json::ApiJson,
        purge::settle,
    },
    ids::ContentId,
    writes::{self, invalid},
};

/// A malformed id names no Album or photo.
fn album_and_asset(
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<(ContentId, Uuid), ApiError> {
    path.map(|Path((id, asset))| (ContentId(id), asset))
        .map_err(|_| ApiError::NotFound("content_not_found"))
}

/// Save a new Album as a Draft by the signed-in User, without photos.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `title`, code `title_length`; field `description`, code `text_too_long`; field `held_on`, code `invalid`).
#[utoipa::path(
    post,
    path = "/admin/albums",
    operation_id = "createAlbum",
    tag = "albums",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewAlbum,
    responses(
        (status = 201, description = "The new Draft", body = Album),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes title_length, text_too_long, invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_album(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewAlbum>, ApiError>,
) -> Result<(StatusCode, Json<Album>), ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let created = albums::create(&state.db, &Actor::from(&user), input).await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// An Album for its editor, with its photos in order.
///
/// # Errors
/// 403 `permission_denied`; 404 `content_not_found`.
#[utoipa::path(
    get,
    path = "/admin/albums/{id}",
    operation_id = "getAlbum",
    tag = "albums",
    params(("id" = Uuid, Path, description = "Album id")),
    security(("session" = [])),
    responses(
        (status = 200, description = "The Album", body = Album),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Album (code content_not_found)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_album(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<Json<Album>, ApiError> {
    user.require_any(&CONTENT)?;
    let id = content_id(id)?;
    albums::get(&state.db, &Actor::from(&user), id)
        .await
        .map(Json)
}

/// Replace the title, description and date of an Album; its photos are
/// changed by the photo routes. A Published one purges the public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (as for creating, and `required` for a missing `description` or `held_on`); 404 `content_not_found`; 409 `stale_write`.
#[utoipa::path(
    put,
    path = "/admin/albums/{id}",
    operation_id = "putAlbum",
    tag = "albums",
    params(
        ("id" = Uuid, Path, description = "Album id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = AlbumUpdate,
    responses(
        (status = 200, description = "The saved Album", body = Album),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Album (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "updated_at is not the stored one (code stale_write)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid fields (code validation_failed; field codes as for creating, and required)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn put_album(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<AlbumUpdate>, ApiError>,
) -> Result<Json<Album>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = albums::update(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Append photos to an Album in the given order; one already in it is
/// ignored. Needs no `updated_at` and does not change the Album's. A Published
/// Album purges the public cache.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (field `asset_ids`, codes `photo_not_image`, `too_many_photos`); 404 `content_not_found`.
#[utoipa::path(
    post,
    path = "/admin/albums/{id}/photos",
    operation_id = "addAlbumPhotos",
    tag = "albums",
    params(
        ("id" = Uuid, Path, description = "Album id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = NewAlbumPhotos,
    responses(
        (status = 200, description = "The Album with its photos", body = Album),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit it (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Album (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "An asset is not an image, or the Album would hold over 300 photos (code validation_failed; field asset_ids, codes photo_not_image, too_many_photos)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn add_album_photos(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<NewAlbumPhotos>, ApiError>,
) -> Result<Json<Album>, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = albums::add_photos(&state.db, &Actor::from(&user), id, input).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Set the caption of a photo; `null` clears it.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 422 `validation_failed` (field `caption`, codes `required`, `text_too_long`); 404 `content_not_found` or `album_photo_not_found`.
#[utoipa::path(
    patch,
    path = "/admin/albums/{id}/photos/{asset_id}",
    operation_id = "updateAlbumPhoto",
    tag = "albums",
    params(
        ("id" = Uuid, Path, description = "Album id"),
        ("asset_id" = Uuid, Path, description = "The photo's asset id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PhotoCaption,
    responses(
        (status = 204, description = "The caption is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit the Album (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Album (code content_not_found) or photo (code album_photo_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid caption (code validation_failed; field caption, codes required, text_too_long)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_album_photo(
    State(state): State<AppState>,
    user: CurrentUser,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
    body: Result<ApiJson<PhotoCaption>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let (id, asset) = album_and_asset(path)?;
    let outcome = albums::set_caption(&state.db, &Actor::from(&user), id, asset, input).await?;
    settle(&state, outcome).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Take a photo out of an Album; the uploaded file stays in the library.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 404 `content_not_found` or `album_photo_not_found`.
#[utoipa::path(
    delete,
    path = "/admin/albums/{id}/photos/{asset_id}",
    operation_id = "removeAlbumPhoto",
    tag = "albums",
    params(
        ("id" = Uuid, Path, description = "Album id"),
        ("asset_id" = Uuid, Path, description = "The photo's asset id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The photo is out of the Album"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit the Album (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Album (code content_not_found) or photo (code album_photo_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The photo is the last ready one of a Published Album (code album_empty)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn remove_album_photo(
    State(state): State<AppState>,
    user: CurrentUser,
    path: Result<Path<(Uuid, Uuid)>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require_any(&CONTENT)?;
    let (id, asset) = album_and_asset(path)?;
    let outcome = albums::remove_photo(&state.db, &Actor::from(&user), id, asset).await?;
    settle(&state, outcome).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the photos of an Album in the submitted order.
///
/// # Errors
/// 403 `permission_denied` or `content_not_editable`; 404 `content_not_found`; 422 `order_mismatch` unless `ids` is exactly the assets of the Album's photos.
#[utoipa::path(
    put,
    path = "/admin/albums/{id}/photos/order",
    operation_id = "reorderAlbumPhotos",
    tag = "albums",
    params(
        ("id" = Uuid, Path, description = "Album id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = PhotoOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied), or the User may not edit the Album (code content_not_editable)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Album (code content_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the Album's photos (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_album_photos(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<PhotoOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require_any(&CONTENT)?;
    let ApiJson(input) = body?;
    let id = content_id(id)?;
    let outcome = albums::reorder_photos(&state.db, &Actor::from(&user), id, &input).await?;
    settle(&state, outcome).await;
    Ok(StatusCode::NO_CONTENT)
}

/// The page of the public list. Empty text counts as absent.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicAlbumsQuery {
    /// From 1; 12 Albums per page.
    page: Option<String>,
}

/// Published Albums, newest first publication first.
///
/// # Errors
/// 404 `village_not_initialized` (checked first); 422 `validation_failed` (field `page`, code `invalid`).
#[utoipa::path(
    get,
    path = "/public/albums",
    operation_id = "listPublicAlbums",
    tag = "public",
    params(PublicAlbumsQuery),
    responses(
        (status = 200, description = "A page of published Albums and their total", body = PublicAlbumPage),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid page (code validation_failed; field page, code invalid)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_public_albums(
    State(state): State<AppState>,
    query: Result<Query<PublicAlbumsQuery>, QueryRejection>,
) -> Result<Json<PublicAlbumPage>, ApiError> {
    writes::ensure_village(&state.db).await?;
    let Query(query) =
        query.map_err(|_| ApiError::Validation(vec![invalid("query", "invalid")]))?;
    let page = content::page_number(query.page.as_deref())?;
    albums::public_list(&state.db, page).await.map(Json)
}

/// The published Album at an address, or the current address of an old one
/// (`moved`; the public site answers it with a 301, D-25). Only ready photos
/// appear.
///
/// # Errors
/// 404 `not_found` or `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/albums/{slug}",
    operation_id = "getPublicAlbum",
    tag = "public",
    params(("slug" = String, Path, description = "The Album's Slug")),
    responses(
        (status = 200, description = "The Album (result found), or its current Slug (result moved)", body = PublicAlbumLookup),
        (status = 404, description = "No published Album has or had this Slug (code not_found), or the Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_album(
    State(state): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<PublicAlbumLookup>, ApiError> {
    writes::ensure_village(&state.db).await?;
    albums::public_detail(&state.db, &slug).await.map(Json)
}

/// The photos of the sign-in carousel: the first ready photo of each of the
/// five most recently published Albums, newest first, captioned with the
/// Album's title. Empty when there is none.
///
/// # Errors
/// 404 `village_not_initialized`.
#[utoipa::path(
    get,
    path = "/public/sign-in-photos",
    operation_id = "getSignInPhotos",
    tag = "public",
    responses(
        (status = 200, description = "At most five photos", body = Vec<SignInPhoto>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_sign_in_photos(
    State(state): State<AppState>,
) -> Result<Json<Vec<SignInPhoto>>, ApiError> {
    writes::ensure_village(&state.db).await?;
    albums::sign_in_photos(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(create_album))
        .routes(routes!(get_album, put_album))
        .routes(routes!(add_album_photos))
        .routes(routes!(reorder_album_photos))
        .routes(routes!(update_album_photo, remove_album_photo))
        .routes(routes!(list_public_albums))
        .routes(routes!(get_public_album))
        .routes(routes!(get_sign_in_photos))
}
