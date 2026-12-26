use utoipa::{
    Modify, OpenApi,
    openapi::security::{ApiKey, ApiKeyValue, SecurityScheme},
};

/// Registers the cookie security scheme the authenticated paths refer to.
struct SessionCookie;

impl Modify for SessionCookie {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "session",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::new(
                crate::auth::session::COOKIE_NAME,
            ))),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Pranata API",
        description = "Village website and administration API.",
        // The contract's own version, not the release version: a release
        // bumps the crate version, and tying the document to it would change
        // the committed contract and every generated client file on each
        // release. `/api/healthz` reports the release version.
        version = "1",
    ),
    components(schemas(
        crate::error::Problem,
        crate::error::FieldError,
        // Named by a filter parameter only, so no response pulls it in.
        crate::content::events::When,
        // Travels as JSON in a part of a form, which the form cannot say.
        crate::population::import::Choice,
    )),
    modifiers(&SessionCookie)
)]
pub struct ApiDoc;

/// The `OpenAPI` document, assembled from every registered path.
#[must_use]
pub fn document() -> utoipa::openapi::OpenApi {
    crate::http::api_router(&crate::http::client_ip::auth_limiter())
        .split_for_parts()
        .1
}
