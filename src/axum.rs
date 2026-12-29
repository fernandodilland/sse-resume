use crate::{Error, EventId, Follow, Store};
use axum_core::{
    body::Body,
    extract::FromRequestParts,
    response::{IntoResponse, Response},
};
use http::{StatusCode, header, request::Parts};
use std::fmt;

/// Extracts the `Last-Event-ID` header, which browsers send when they reconnect.
///
/// Contains `None` if this is the first connection.
#[cfg_attr(docsrs, doc(cfg(feature = "axum-08")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::exhaustive_structs)]
pub struct LastEventId(pub Option<EventId>);

impl<S: Sync> FromRequestParts<S> for LastEventId {
    type Rejection = InvalidEventId;

    fn from_request_parts(
        parts: &mut Parts,
        _: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        let id = match parts.headers.get("last-event-id") {
            // An empty identifier means that there is none.
            Some(value) if !value.is_empty() => {
                let id = value.to_str().ok().and_then(|id| id.parse().ok());
                id.map(|id| Self(Some(id))).ok_or(InvalidEventId(()))
            }
            _ => Ok(Self(None)),
        };
        std::future::ready(id)
    }
}

/// The `Last-Event-ID` header does not come from this crate. The response is a
/// `400 Bad Request`.
#[cfg_attr(docsrs, doc(cfg(feature = "axum-08")))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidEventId(());

impl fmt::Display for InvalidEventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid Last-Event-ID header")
    }
}

impl std::error::Error for InvalidEventId {}

impl IntoResponse for InvalidEventId {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, self.to_string()).into_response()
    }
}

/// Sends the events, or `204 No Content` if there are none left.
#[cfg_attr(docsrs, doc(cfg(feature = "axum-08")))]
impl<S: Store> IntoResponse for Follow<S> {
    fn into_response(self) -> Response {
        if self.is_finished() {
            return StatusCode::NO_CONTENT.into_response();
        }
        let headers = [
            (header::CONTENT_TYPE, "text/event-stream"),
            (header::CACHE_CONTROL, "no-cache"),
            // Otherwise nginx would hold back the events until its buffer is full.
            (header::HeaderName::from_static("x-accel-buffering"), "no"),
        ];
        (headers, Body::from_stream(self.into_sse())).into_response()
    }
}

/// `404 Not Found` or, if the client has to start over, `410 Gone`. Browsers do
/// not reconnect after either of them. Failures of the store are a `503 Service
/// Unavailable` without details.
#[cfg_attr(docsrs, doc(cfg(feature = "axum-08")))]
impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Gap => StatusCode::GONE,
            Self::Store(_) => StatusCode::SERVICE_UNAVAILABLE,
        };
        (status, self.to_string()).into_response()
    }
}
