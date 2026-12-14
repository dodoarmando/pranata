//! JSON request bodies that fail with a problem document.

use axum::{
    extract::{FromRequest, Request, rejection::JsonRejection},
    http::StatusCode,
};
use serde::de::DeserializeOwned;

use crate::ApiError;

/// Like [`axum::Json`] as an extractor, but every rejection is an
/// `application/problem+json` document: 415 `json_required` when the request
/// is not marked as JSON, 413 `file_too_large` when the body is over the
/// route's limit, 400 `invalid_json` for anything else.
///
/// The rejection runs before the handler body, so a handler that checks a
/// Permission first takes `Result<ApiJson<T>, ApiError>`, calls
/// `user.require(..)?` and only then unwraps the body.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(request, state).await {
            Ok(axum::Json(value)) => Ok(Self(value)),
            Err(JsonRejection::MissingJsonContentType(_)) => {
                Err(ApiError::Unsupported("json_required"))
            }
            Err(rejection) if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE => {
                Err(ApiError::TooLarge("file_too_large"))
            }
            Err(_) => Err(ApiError::BadRequest("invalid_json")),
        }
    }
}
