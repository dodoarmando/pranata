use axum::{Router, http::Request, middleware};
use tower_http::{
    request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer},
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, info_span};

use super::client_ip::{client_ip, peer_of};

pub const HEADER: &str = "x-request-id";

/// The longest caller-supplied request ID we keep.
const MAX_LEN: usize = 64;

/// A caller's ID is kept only as 1 to [`MAX_LEN`] characters of `[A-Za-z0-9._-]`.
fn is_well_formed(value: &[u8]) -> bool {
    (1..=MAX_LEN).contains(&value.len())
        && value
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Drop a caller-supplied ID that is not well formed, so the next layer
/// generates a fresh one. The rejected value is never logged or echoed.
async fn drop_odd_id(
    mut request: Request<axum::body::Body>,
    next: middleware::Next,
) -> axum::response::Response {
    let headers = request.headers_mut();
    let odd = headers
        .get_all(HEADER)
        .iter()
        .any(|v| !is_well_formed(v.as_bytes()));
    if odd {
        headers.remove(HEADER);
    }
    next.run(request).await
}

/// Give every request an ID (keeping a well-formed caller-supplied one), put
/// it on the tracing span and echo it back in the response.
pub fn layer(router: Router) -> Router {
    router
        .layer(PropagateRequestIdLayer::new(
            axum::http::HeaderName::from_static(HEADER),
        ))
        .layer(
            TraceLayer::new_for_http()
                .on_response(DefaultOnResponse::new().level(Level::INFO))
                .make_span_with(|request: &Request<_>| {
                    let request_id = request
                        .headers()
                        .get(HEADER)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or_default();
                    let client_ip = client_ip(request.headers(), peer_of(request))
                        .map_or_else(String::new, |ip| ip.to_string());
                    info_span!(
                        "request",
                        %request_id,
                        %client_ip,
                        method = %request.method(),
                        path = %request.uri().path(),
                    )
                }),
        )
        .layer(SetRequestIdLayer::new(
            axum::http::HeaderName::from_static(HEADER),
            MakeRequestUuid,
        ))
        .layer(middleware::from_fn(drop_odd_id))
}
