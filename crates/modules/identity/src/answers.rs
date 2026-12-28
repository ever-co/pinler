// SPDX-License-Identifier: Apache-2.0
//! Answers that send the browser on or set its cookies.

use axum::http::header::{CONTENT_TYPE, LOCATION, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{AppendHeaders, IntoResponse, Response};

/// An answer that sets these cookies.
pub(crate) fn with_cookies(cookies: Vec<HeaderValue>, answer: impl IntoResponse) -> Response {
    let cookies = cookies.into_iter().map(|cookie| (SET_COOKIE, cookie));
    (AppendHeaders(cookies), answer).into_response()
}

/// Sends the browser on to an address, with the sentence the old server wrote beside it.
pub(crate) fn see_other(to: &str) -> Response {
    let text = format!("See Other. Redirecting to {to}");
    let headers = [
        (LOCATION, to.to_owned()),
        (CONTENT_TYPE, "text/plain; charset=utf-8".to_owned()),
    ];
    (StatusCode::SEE_OTHER, headers, text).into_response()
}

/// Sends the browser on after a link, as the old server did: 302, and the address as it was given.
pub(crate) fn found(to: &str) -> Response {
    let location = HeaderValue::try_from(to).ok();
    let location = location.map(|location| [(LOCATION, location)]);
    match location {
        Some(location) => (StatusCode::FOUND, location).into_response(),
        None => StatusCode::FOUND.into_response(),
    }
}
