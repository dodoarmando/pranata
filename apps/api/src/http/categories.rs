//! Category and Contact Category routes. Reads need `content.write` or
//! `content.publish`, writes `content.publish`; the public list needs nothing.
//! The rules live in [`crate::categories`].

use axum::{
    Json,
    extract::{Path, State, rejection::PathRejection},
    http::StatusCode,
};
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::{
    ApiError, AppState,
    access::Permission,
    auth::CurrentUser,
    categories::{
        self, Category, CategoryOrder, CategoryUpdate, ContactCategory, ContactCategoryOrder,
        ContactCategoryUpdate, NewCategory, NewContactCategory, PublicCategory,
    },
    error::Problem,
    http::{
        json::ApiJson,
        purge::{purge_now, settle},
    },
    ids::{CategoryId, ContactCategoryId},
};

const READ: [Permission; 2] = [Permission::ContentWrite, Permission::ContentPublish];

/// A malformed id names no Category.
fn category_id(path: Result<Path<Uuid>, PathRejection>) -> Result<CategoryId, ApiError> {
    path.map(|Path(id)| CategoryId(id))
        .map_err(|_| ApiError::NotFound("category_not_found"))
}

/// Every Category, in order.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/categories",
    operation_id = "listCategories",
    tag = "categories",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every Category", body = Vec<Category>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_categories(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<Category>>, ApiError> {
    user.require_any(&READ)?;
    categories::category::list(&state.db).await.map(Json)
}

/// Add a Category after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, codes `name_length`, `too_many_items`); 409 `category_name_taken`.
#[utoipa::path(
    post,
    path = "/admin/categories",
    operation_id = "createCategory",
    tag = "categories",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewCategory,
    responses(
        (status = 201, description = "The new Category", body = Category),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The name is taken ignoring case (code category_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name, or 30 already exist (code validation_failed; field codes name_length, too_many_items)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_category(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewCategory>, ApiError>,
) -> Result<(StatusCode, Json<Category>), ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let (created, job) = categories::category::create(&state.db, user.id, &input.name).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Rename a Category, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code `name_length`); 404 `category_not_found`; 409 `category_name_taken`.
#[utoipa::path(
    patch,
    path = "/admin/categories/{id}",
    operation_id = "updateCategory",
    tag = "categories",
    params(
        ("id" = Uuid, Path, description = "Category id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = CategoryUpdate,
    responses(
        (status = 200, description = "The renamed Category", body = Category),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Category (code category_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Another one has the name, ignoring case (code category_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name (code validation_failed; field code name_length)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_category(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<CategoryUpdate>, ApiError>,
) -> Result<Json<Category>, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let id = category_id(id)?;
    let outcome = categories::category::rename(&state.db, user.id, id, &input.name).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete a Category nothing refers to, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `category_not_found`; 409 `category_builtin` for "Umum" or `category_in_use`.
#[utoipa::path(
    delete,
    path = "/admin/categories/{id}",
    operation_id = "deleteCategory",
    tag = "categories",
    params(
        ("id" = Uuid, Path, description = "Category id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The Category is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Category (code category_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The built-in Category cannot be deleted (code category_builtin), or Events or News Posts still use it (code category_in_use)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_category(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let id = category_id(id)?;
    let job = categories::category::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the Categories in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current ones.
#[utoipa::path(
    put,
    path = "/admin/categories/order",
    operation_id = "reorderCategories",
    tag = "categories",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = CategoryOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current ones (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_categories(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<CategoryOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    if let Some(job) = categories::category::reorder(&state.db, user.id, &input.ids).await? {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// A malformed id names no Contact Category.
fn contact_category_id(
    path: Result<Path<Uuid>, PathRejection>,
) -> Result<ContactCategoryId, ApiError> {
    path.map(|Path(id)| ContactCategoryId(id))
        .map_err(|_| ApiError::NotFound("contact_category_not_found"))
}

/// Every Contact Category, in order.
///
/// # Errors
/// 403 `permission_denied`.
#[utoipa::path(
    get,
    path = "/admin/contact-categories",
    operation_id = "listContactCategories",
    tag = "categories",
    security(("session" = [])),
    responses(
        (status = 200, description = "Every Contact Category", body = Vec<ContactCategory>),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.write and content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn list_contact_categories(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Vec<ContactCategory>>, ApiError> {
    user.require_any(&READ)?;
    categories::contact_category::list(&state.db)
        .await
        .map(Json)
}

/// Add a Contact Category after the others, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, codes `name_length`, `too_many_items`); 409 `contact_category_name_taken`.
#[utoipa::path(
    post,
    path = "/admin/contact-categories",
    operation_id = "createContactCategory",
    tag = "categories",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = NewContactCategory,
    responses(
        (status = 201, description = "The new Contact Category", body = ContactCategory),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "The name is taken ignoring case (code contact_category_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name, or 30 already exist (code validation_failed; field codes name_length, too_many_items)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn create_contact_category(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<NewContactCategory>, ApiError>,
) -> Result<(StatusCode, Json<ContactCategory>), ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let (created, job) =
        categories::contact_category::create(&state.db, user.id, &input.name).await?;
    purge_now(&state, job).await;
    Ok((StatusCode::CREATED, Json(created)))
}

/// Rename a Contact Category, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `validation_failed` (field `name`, code `name_length`); 404 `contact_category_not_found`; 409 `contact_category_name_taken`.
#[utoipa::path(
    patch,
    path = "/admin/contact-categories/{id}",
    operation_id = "updateContactCategory",
    tag = "categories",
    params(
        ("id" = Uuid, Path, description = "Contact Category id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    request_body = ContactCategoryUpdate,
    responses(
        (status = 200, description = "The renamed Contact Category", body = ContactCategory),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Contact Category (code contact_category_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Another one has the name, ignoring case (code contact_category_name_taken)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "Invalid name (code validation_failed; field code name_length)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn update_contact_category(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
    body: Result<ApiJson<ContactCategoryUpdate>, ApiError>,
) -> Result<Json<ContactCategory>, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    let id = contact_category_id(id)?;
    let outcome = categories::contact_category::rename(&state.db, user.id, id, &input.name).await?;
    Ok(Json(settle(&state, outcome).await))
}

/// Delete a Contact Category nothing refers to, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 404 `contact_category_not_found`; 409 `contact_category_in_use`.
#[utoipa::path(
    delete,
    path = "/admin/contact-categories/{id}",
    operation_id = "deleteContactCategory",
    tag = "categories",
    params(
        ("id" = Uuid, Path, description = "Contact Category id"),
        ("x-csrf-token" = String, Header, description = "The CSRF token from sign-in"),
    ),
    security(("session" = [])),
    responses(
        (status = 204, description = "The Contact Category is deleted"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 404, description = "No such Contact Category (code contact_category_not_found)", body = Problem, content_type = "application/problem+json"),
        (status = 409, description = "Important Contacts still use it (code contact_category_in_use)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn delete_contact_category(
    State(state): State<AppState>,
    user: CurrentUser,
    id: Result<Path<Uuid>, PathRejection>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let id = contact_category_id(id)?;
    let job = categories::contact_category::delete(&state.db, user.id, id).await?;
    purge_now(&state, job).await;
    Ok(StatusCode::NO_CONTENT)
}

/// Put the Contact Categories in the submitted order, then purge the public cache.
///
/// # Errors
/// 403 `permission_denied`; 422 `order_mismatch` unless `ids` is exactly the current ones.
#[utoipa::path(
    put,
    path = "/admin/contact-categories/order",
    operation_id = "reorderContactCategories",
    tag = "categories",
    params(("x-csrf-token" = String, Header, description = "The CSRF token from sign-in")),
    security(("session" = [])),
    request_body = ContactCategoryOrder,
    responses(
        (status = 204, description = "The new order is saved"),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
        (status = 400, description = "Body is not valid JSON (code invalid_json)", body = Problem, content_type = "application/problem+json"),
        (status = 403, description = "The Role lacks content.publish (code permission_denied)", body = Problem, content_type = "application/problem+json"),
        (status = 415, description = "Request is not marked as JSON (code json_required)", body = Problem, content_type = "application/problem+json"),
        (status = 422, description = "The list is not exactly the current ones (code order_mismatch)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn reorder_contact_categories(
    State(state): State<AppState>,
    user: CurrentUser,
    body: Result<ApiJson<ContactCategoryOrder>, ApiError>,
) -> Result<StatusCode, ApiError> {
    user.require(Permission::ContentPublish)?;
    let ApiJson(input) = body?;
    if let Some(job) = categories::contact_category::reorder(&state.db, user.id, &input.ids).await?
    {
        purge_now(&state, job).await;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// The Categories for the public filters, in order.
///
/// # Errors
/// 404 `village_not_initialized` before `pranata village init` has run.
#[utoipa::path(
    get,
    path = "/public/categories",
    operation_id = "getPublicCategories",
    tag = "public",
    responses(
        (status = 200, description = "Every Category, in order", body = Vec<PublicCategory>),
        (status = 404, description = "The Village is not initialised yet (code village_not_initialized)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_public_categories(
    State(state): State<AppState>,
) -> Result<Json<Vec<PublicCategory>>, ApiError> {
    categories::public(&state.db).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(list_categories, create_category))
        .routes(routes!(reorder_categories))
        .routes(routes!(update_category, delete_category))
        .routes(routes!(list_contact_categories, create_contact_category))
        .routes(routes!(reorder_contact_categories))
        .routes(routes!(update_contact_category, delete_contact_category))
        .routes(routes!(get_public_categories))
}
