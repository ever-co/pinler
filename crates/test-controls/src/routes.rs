// SPDX-License-Identifier: Apache-2.0
//! The addresses a test calls.

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{ApiError, ApiResult, Body};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;

use crate::clock::{ControlledClock, OutOfRange, Shown};
use crate::due::{DueParts, DueWork, Named, Ran};

/// What a test moves in a running server.
#[derive(Clone)]
pub struct TestControls {
    secret: Secret,
    clock: Arc<ControlledClock>,
    due: DueParts,
}

impl std::fmt::Debug for TestControls {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("TestControls")
            .field(&self.clock)
            .finish()
    }
}

impl TestControls {
    /// Controls for whoever knows the secret. The server has to take its time from this clock.
    #[must_use]
    pub fn new(secret: Secret, clock: Arc<ControlledClock>) -> Self {
        Self {
            secret,
            clock,
            due: DueParts::default(),
        }
    }

    /// With a part of the server whose work waits. The parts are asked in the order in which they were added.
    #[must_use]
    pub fn with(mut self, part: Arc<dyn DueWork>) -> Self {
        self.due.add(part);
        self
    }

    /// Their addresses.
    pub fn router(self) -> Router {
        let known = from_fn_with_state(self.clone(), only_who_knows_the_secret);
        Router::new()
            .route("/set-clock", post(set_clock))
            .route("/advance", post(advance))
            .route("/run-due", post(run_due))
            .route_layer(known)
            .with_state(self)
    }

    fn knows_the_secret(&self, headers: &HeaderMap) -> bool {
        let sent = headers.get(header::AUTHORIZATION);
        let sent = sent.and_then(|value| value.to_str().ok());
        let sent = sent.and_then(|value| value.strip_prefix("Bearer "));
        sent.is_some_and(|sent| !sent.is_empty() && sent == self.secret.reveal())
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SetClock {
    #[serde(default, with = "time::serde::rfc3339::option")]
    now: Option<OffsetDateTime>,
    #[serde(default)]
    runs: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Advance {
    #[schema(minimum = 0)]
    seconds: i64,
}

#[derive(Debug, Serialize)]
struct ClockAnswer {
    #[serde(with = "time::serde::rfc3339")]
    now: OffsetDateTime,
    runs: bool,
}

#[derive(Debug, Serialize)]
struct RanAnswer {
    /// How many pieces each part ran.
    ran: Ran,
    /// What each part ran, by name, so a test can wait for its own piece whatever else was due.
    names: Named,
}

async fn only_who_knows_the_secret(
    State(controls): State<TestControls>,
    request: Request,
    next: Next,
) -> ApiResult<Response> {
    if !controls.knows_the_secret(request.headers()) {
        let refused =
            Problem::unauthorized("Send the secret of the test controls as a bearer token.");
        return Err(refused.into());
    }
    Ok(next.run(request).await)
}

async fn set_clock(
    State(controls): State<TestControls>,
    Body(asked): Body<SetClock>,
) -> ApiResult<Json<ClockAnswer>> {
    shown(controls.clock.set(asked.now, asked.runs))
}

async fn advance(
    State(controls): State<TestControls>,
    Body(asked): Body<Advance>,
) -> ApiResult<Json<ClockAnswer>> {
    shown(controls.clock.advance(Duration::seconds(asked.seconds)))
}

fn shown(moved: Result<Shown, OutOfRange>) -> ApiResult<Json<ClockAnswer>> {
    let Shown { now, runs } = moved.map_err(|error| Problem::bad_request(error.to_string()))?;
    tracing::info!(%now, runs, "a test set the clock");
    Ok(Json(ClockAnswer { now, runs }))
}

/// Goes on when the caller hangs up: work that is cut off would keep its place, and a clock that stands never frees it.
async fn run_due(State(controls): State<TestControls>) -> ApiResult<Json<RanAnswer>> {
    let running = tokio::spawn(async move { controls.due.run().await });
    let ended = running.await.map_err(ApiError::internal)?;
    let done = ended.map_err(|reason| Problem::new(500, "due_work_failed", reason))?;
    Ok(Json(RanAnswer {
        ran: done.ran,
        names: done.names,
    }))
}
