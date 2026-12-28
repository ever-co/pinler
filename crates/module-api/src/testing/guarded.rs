// SPDX-License-Identifier: Apache-2.0
//! The guard of the server in front of one module, for a test that needs the decision of who may call.

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Request, header};
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{AllOn, AppAddress, FromBrowser, OtherOrigins, RateLimits};
use url::Url;

/// As much body as the server takes by default.
const BODY_BYTES: usize = 2 * 1024 * 1024;

/// The page of the app when the host has no public address.
pub(super) const PAGE: &str = "https://app.example.com";

/// A request as the web app passes it on from one of its pages: it names the page, and the door marks it.
pub(super) fn from_page(request: Request<Body>, page: Url) -> Request<Body> {
    let (mut parts, body) = request.into_parts();
    let origin = page.origin().ascii_serialization();
    let origin = HeaderValue::from_str(&origin).expect("an origin");
    parts.headers.insert(header::ORIGIN, origin);
    FromBrowser::mark(&mut parts, &AppAddress(Some(page)));
    Request::from_parts(parts, body)
}

/// Every request comes from the same caller, or from nobody.
struct OneCaller(Option<Principal>);

#[async_trait]
impl CredentialProvider for OneCaller {
    async fn resolve(&self, _: &Parts, _: &CredentialNeed) -> Result<Option<Principal>, Problem> {
        Ok(self.0.clone())
    }
}

/// A guard that decides as the server does, with these scopes and permissions, and counts no call.
pub(super) fn guard(grants: Grants, caller: Option<&Principal>, clock: Arc<dyn Clock>) -> Guard {
    Guard::new(GuardParts {
        provider: Arc::new(OneCaller(caller.cloned())),
        grants,
        switches: Arc::new(AllOn),
        limits: RateLimits::new(HashMap::new(), clock),
        origins: OtherOrigins::new(Vec::new()),
        demo: false,
        body_bytes: BODY_BYTES,
    })
}
