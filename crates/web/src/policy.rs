// SPDX-License-Identifier: Apache-2.0
//! What a page may load and run.

use axum::extract::Request;
use axum::http::header::{CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, X_FRAME_OPTIONS};
use axum::http::{HeaderMap, HeaderName, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use ever_pinler_http::{ApiError, Nonce};

/// The first signs a browser in without a click, and on the second one click moves a person into the workspace of
/// somebody else, so no other site may show them inside a frame. The other pages may be shown in one, as they always
/// could.
const NOT_IN_A_FRAME: [&str; 2] = ["/start", "/join"];
/// Its address holds the token of a link that sets a new password, so no request it makes names the address.
const NAMES_NO_REFERRER: &str = "/reset-password";
/// The address of a page a link opens holds its token too, behind the `#`.
const SHARED: &str = "/shared/";

/// A report to print and a page a link opens show the work of one project, so no search engine lists them.
const NOT_LISTED: [&str; 2] = ["/print/", "/shared/"];
const ROBOTS: HeaderName = HeaderName::from_static("x-robots-tag");

/// Gives a page its nonce before it is written, and its policy after. An answer that brings a policy of its own keeps
/// it.
pub(crate) async fn set_content_policy(mut request: Request, next: Next) -> Response {
    let nonce = match Nonce::new() {
        Ok(nonce) => nonce,
        Err(error) => return error.into_response(),
    };
    // The app opens the same page whatever the case of its address and with slashes to spare at both ends, so the rules
    // read it in small letters with one slash in front.
    let path = format!("/{}", request.uri().path().trim_matches('/')).to_ascii_lowercase();
    let frames = !NOT_IN_A_FRAME.contains(&path.as_str());
    let names_referrer = path != NAMES_NO_REFERRER && !path.starts_with(SHARED);
    let is_listed = !NOT_LISTED.iter().any(|start| path.starts_with(start));
    request.extensions_mut().insert(nonce.clone());
    let mut answer = next.run(request).await;
    if !is_page(answer.headers()) {
        return answer;
    }
    let policy = match HeaderValue::try_from(policy(&nonce, frames)) {
        Ok(policy) => policy,
        Err(error) => return ApiError::internal(error).into_response(),
    };
    let headers = answer.headers_mut();
    headers.entry(CONTENT_SECURITY_POLICY).or_insert(policy);
    if !frames {
        headers.insert(X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    }
    if !names_referrer {
        headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    }
    if !is_listed {
        headers.insert(ROBOTS, HeaderValue::from_static("noindex, nofollow"));
    }
    answer
}

fn is_page(headers: &HeaderMap) -> bool {
    let kind = headers.get(CONTENT_TYPE);
    kind.is_some_and(|kind| kind.as_bytes().starts_with(b"text/html"))
}

/// Styles in an attribute stay allowed: the positions of charts and of open menus are written that way, and they can
/// run nothing.
fn policy(nonce: &Nonce, frames: bool) -> String {
    let nonce = nonce.as_str();
    let mut policy = format!(
        "default-src 'self'; script-src 'self' 'nonce-{nonce}'; style-src 'self' 'nonce-{nonce}'; \
         style-src-attr 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; connect-src 'self'; \
         object-src 'none'; base-uri 'self'"
    );
    if !frames {
        policy.push_str("; frame-ancestors 'none'");
    }
    policy
}
