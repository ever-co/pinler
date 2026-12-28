// SPDX-License-Identifier: Apache-2.0
//! What happens around every request: who sent it, a number to find it by, a line in the log and a measurement.

use std::any::Any;
use std::net::SocketAddr;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_http::{ApiError, ClientAddress, FailureLog, Operation};
use ever_pinler_metrics::Prometheus;
use futures_util::FutureExt as _;
use tracing::Instrument as _;

const REQUEST_ID: HeaderName = HeaderName::from_static("x-request-id");

/// Stands for a file, a page and a question whether the server runs. There are many of them and they say little.
const NO_OPERATION: &str = "none";

/// What the watch needs.
#[derive(Clone)]
pub(crate) struct Watch {
    /// The header in which a proxy says where a request comes from.
    pub client_address: Option<HeaderName>,
    pub metrics: Arc<Prometheus>,
    pub ids: Arc<dyn IdGenerator>,
}

/// Puts the watch around every route of a router. A request made inside the process, such as the call of an agent's
/// tool, keeps the address and the number of the request it came from.
pub(crate) fn watched(router: Router, watch: Watch) -> Router {
    router.layer(from_fn_with_state(watch, around_a_request))
}

async fn around_a_request(
    State(watch): State<Watch>,
    mut request: Request,
    next: Next,
) -> Response {
    let started = Instant::now();
    let method = method_label(request.method());
    let connection = request.extensions().get::<ConnectInfo<SocketAddr>>();
    let connection = connection.map(|ConnectInfo(connection)| connection.ip());
    if let Some(connection) = connection {
        let named = watch.client_address.as_ref();
        let address = ClientAddress::of(request.headers(), named, connection);
        request.extensions_mut().insert(address);
    }
    let id = given_id(request.headers()).unwrap_or_else(|| new_id(&watch));
    request.headers_mut().insert(REQUEST_ID, id.clone());
    let span = tracing::info_span!("request", id = id.to_str().unwrap_or_default());

    let answered = AssertUnwindSafe(next.run(request)).catch_unwind();
    let answered = answered.instrument(span.clone()).await;
    let failed = |panic: Box<dyn Any + Send>| ApiError::internal(reason(&*panic)).into_response();
    let mut answer = answered.unwrap_or_else(failed);

    let took = started.elapsed();
    let operation = answer.extensions().get::<Arc<Operation>>();
    let operation = operation.map_or(NO_OPERATION, |operation| operation.id.as_str());
    let status = answer.status().as_u16();
    watch.metrics.request(operation, method, status, took);
    span.in_scope(|| {
        let ms = took.as_millis();
        if operation == NO_OPERATION {
            tracing::debug!(method, status, ms, "answered");
        } else {
            tracing::info!(operation, method, status, ms, "answered");
        }
        if let Some(FailureLog(reason)) = answer.extensions().get() {
            tracing::error!(operation, reason, "failed");
        }
    });
    answer.headers_mut().insert(REQUEST_ID, id);
    answer
}

/// The number somebody before us gave the request, when it is one that can stand in a log.
fn given_id(headers: &HeaderMap) -> Option<HeaderValue> {
    let id = headers.get(REQUEST_ID)?;
    let sound = |byte: &u8| byte.is_ascii_alphanumeric() || b"-_.".contains(byte);
    let length = 1..=100;
    let keeps = length.contains(&id.len()) && id.as_bytes().iter().all(sound);
    keeps.then(|| id.clone())
}

fn new_id(watch: &Watch) -> HeaderValue {
    let id = watch.ids.next().to_string();
    HeaderValue::try_from(id).unwrap_or(HeaderValue::from_static("none"))
}

/// Anybody can invent a method, and a measurement must not grow with it.
fn method_label(method: &Method) -> &'static str {
    match *method {
        Method::GET => "GET",
        Method::HEAD => "HEAD",
        Method::POST => "POST",
        Method::PUT => "PUT",
        Method::PATCH => "PATCH",
        Method::DELETE => "DELETE",
        Method::OPTIONS => "OPTIONS",
        _ => "other",
    }
}

fn reason(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned());
    let text = text.or_else(|| panic.downcast_ref::<String>().cloned());
    text.unwrap_or_else(|| "a handler panicked".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_id(id: &'static str) -> HeaderMap {
        HeaderMap::from_iter([(REQUEST_ID, HeaderValue::from_static(id))])
    }

    #[test]
    fn a_number_that_could_break_a_log_is_not_taken_over() {
        assert_eq!(
            given_id(&with_id("abc-1.2_3")).expect("a number"),
            "abc-1.2_3"
        );
        assert!(given_id(&with_id("a b")).is_none());
        assert!(given_id(&with_id("")).is_none());
        assert!(given_id(&HeaderMap::new()).is_none());
    }
}
