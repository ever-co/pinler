// SPDX-License-Identifier: Apache-2.0
//! What whoever runs the server asks it, at an address nobody else reaches.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use ever_pinler_core::{PLATFORM_VERSION, async_trait};
use ever_pinler_http::{ApiError, no_operation};
use ever_pinler_metrics::{PROMETHEUS_MEDIA_TYPE, Prometheus};
use ever_pinler_worker::CancellationToken;
use futures_util::future::join_all;
use serde::Serialize;

use crate::surface::health;

/// How long a check may take. Whoever asks gives up soon after.
const PATIENCE: Duration = Duration::from_secs(2);

/// Something the server needs before it can answer, such as the database.
#[async_trait]
pub trait Readiness: Send + Sync {
    /// Its name in the answer.
    fn name(&self) -> &'static str;
    /// Whether it is there. The reason is shown to whoever runs the server, so it holds no secret.
    async fn check(&self) -> Result<(), String>;
}

#[derive(Clone)]
pub(crate) struct Private {
    pub checks: Vec<Arc<dyn Readiness>>,
    pub metrics: Arc<Prometheus>,
    /// Cancelled when the server begins to stop.
    pub stopping: CancellationToken,
}

#[derive(Serialize)]
struct Ready {
    status: &'static str,
    checks: BTreeMap<&'static str, String>,
}

pub(crate) fn router(private: Private) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/version", get(version))
        .route("/metrics", get(measurements))
        .fallback(no_operation)
        .method_not_allowed_fallback(no_operation)
        .with_state(private)
}

/// Whether this copy of the server should get requests.
async fn ready(State(private): State<Private>) -> Response {
    if private.stopping.is_cancelled() {
        return not_ready("stopping", BTreeMap::new());
    }
    let asked = private.checks.iter().map(|check| async move {
        let checked = tokio::time::timeout(PATIENCE, check.check()).await;
        let checked = checked.unwrap_or_else(|_| Err("no answer in 2 seconds".to_owned()));
        (check.name(), checked)
    });
    let checked = join_all(asked).await;
    let failed = checked.iter().any(|(_, result)| result.is_err());
    let word = |result: Result<(), String>| result.err().unwrap_or_else(|| "ok".to_owned());
    let checked = checked.into_iter();
    let checks = checked.map(|(name, result)| (name, word(result))).collect();
    if failed {
        return not_ready("not ready", checks);
    }
    let status = "ready";
    Json(Ready { status, checks }).into_response()
}

fn not_ready(status: &'static str, checks: BTreeMap<&'static str, String>) -> Response {
    let answer = Json(Ready { status, checks });
    (StatusCode::SERVICE_UNAVAILABLE, answer).into_response()
}

async fn version() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "version": PLATFORM_VERSION }))
}

async fn measurements(State(private): State<Private>) -> Response {
    match private.metrics.text() {
        Ok(text) => ([(header::CONTENT_TYPE, PROMETHEUS_MEDIA_TYPE)], text).into_response(),
        Err(error) => ApiError::internal(error).into_response(),
    }
}
