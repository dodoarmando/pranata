//! The dashboard route: any signed-in User; what it holds follows the User's
//! Permissions (see [`crate::dashboard`]).

use axum::{Json, extract::State};
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    ApiError, AppState,
    auth::CurrentUser,
    dashboard::{self, Dashboard},
    error::Problem,
};

/// What needs the User's attention, one section per Permission.
///
/// # Errors
/// 401 `unauthenticated` without a session.
#[utoipa::path(
    get,
    path = "/admin/dashboard",
    operation_id = "getDashboard",
    tag = "dashboard",
    security(("session" = [])),
    responses(
        (status = 200, description = "The dashboard; a section is null without its Permission", body = Dashboard),
        (status = 401, description = "Not signed in (code unauthenticated)", body = Problem, content_type = "application/problem+json"),
    )
)]
pub async fn get_dashboard(
    State(state): State<AppState>,
    user: CurrentUser,
) -> Result<Json<Dashboard>, ApiError> {
    dashboard::get(&state, &user).await.map(Json)
}

pub fn router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new().routes(routes!(get_dashboard))
}
