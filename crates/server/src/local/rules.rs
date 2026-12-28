// SPDX-License-Identifier: Apache-2.0
//! The rules of an installation that runs for one person on their own computer. Everybody on the computer and every
//! page in its browser can reach the address, so only a request that names it, and no page of another site, gets
//! through.

use axum::Router;
use axum::extract::{Request, State};
use axum::http::header::{ORIGIN, UPGRADE};
use axum::http::{HeaderMap, Method};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use ever_pinler_core::problem::Problem;
use ever_pinler_http::{ApiError, ApiResult, wrong_origin};

use crate::config::{Address, Addresses};
use crate::running::StartError;
use crate::surface::asked_name;

const HERE: &str = "127.0.0.1";

/// Refuses to listen where another computer can reach.
pub(crate) fn only_here(listen: &Addresses) -> Result<(), StartError> {
    let public = [&listen.web, &listen.api, &listen.mcp];
    let mut all = public.into_iter().chain(&listen.private);
    match all.find(|address| address.host != HERE) {
        Some(Address { host, .. }) => Err(StartError::NotLocal { host: host.clone() }),
        None => Ok(()),
    }
}

/// Puts the rules around every route of a listener at this port.
pub(crate) fn from_this_computer(router: Router, port: u16) -> Router {
    let port = if port == 80 {
        String::new()
    } else {
        format!(":{port}")
    };
    let names = [HERE, "localhost"].map(|name| format!("{name}{port}"));
    router.layer(from_fn_with_state(names, check))
}

async fn check(State(names): State<[String; 2]>, request: Request, next: Next) -> Response {
    match admit(&names, &request) {
        Ok(()) => next.run(request).await,
        Err(refused) => refused.into_response(),
    }
}

fn admit(names: &[String; 2], request: &Request) -> ApiResult<()> {
    // A page of another site can make its own name point at this computer. Then the request asks for that name.
    if !asked_name(request).is_some_and(|name| names.contains(&name)) {
        return Err(unknown_name());
    }
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    // A connection that is upgraded carries messages both ways, so its page is checked as for a change.
    let upgrades = request.headers().contains_key(UPGRADE);
    let may_change = !reads || upgrades;
    if may_change && sent_by_another_site(names, request.headers()) {
        return Err(wrong_origin());
    }
    Ok(())
}

/// A program names no site, a browser always does.
fn sent_by_another_site(names: &[String; 2], headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(ORIGIN) else {
        return false;
    };
    let own = |name: &String| origin.as_bytes() == format!("http://{name}").as_bytes();
    !names.iter().any(own)
}

fn unknown_name() -> ApiError {
    let sentence = "Open Pinler at the address it wrote when it started.";
    Problem::forbidden("wrong_host", sentence).into()
}
