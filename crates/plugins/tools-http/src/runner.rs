// SPDX-License-Identifier: Apache-2.0
//! The runner: prices, runs and polls through the engine of described tools.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_catalog_api::{AccessWay, Cost, Place, Provider};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_tool_runner_api::{
    KEY_REFUSED, PollRequest, Priced, RunAnswer, RunRequest, TOO_MANY_REQUESTS, ToolRunner,
    WORK_FAILED,
};
use ever_pinler_tool_template::runner::{answered, prepare, priced, refused, working};
use ever_pinler_tool_template::{Credentials, Outcome, PreparedTool, Reading, Work};
use serde_json::Value;

use crate::pace::{Pace, Running};
use crate::send::{Sent, Wire, send};

/// Runs described tools over the guarded client.
pub struct HttpRunner {
    outbound: Arc<dyn Outbound>,
    clock: Arc<dyn Clock>,
    pace: Arc<Pace>,
    accounts: BTreeMap<String, Credentials>,
}

impl std::fmt::Debug for HttpRunner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let services: Vec<&String> = self.accounts.keys().collect();
        formatter
            .debug_struct("HttpRunner")
            .field("accounts", &services)
            .finish_non_exhaustive()
    }
}

impl HttpRunner {
    /// A runner with the credentials of each service it has an account for, by the id of the service.
    #[must_use]
    pub fn new(
        outbound: Arc<dyn Outbound>,
        clock: Arc<dyn Clock>,
        pace: Arc<Pace>,
        accounts: BTreeMap<String, Credentials>,
    ) -> Self {
        Self {
            outbound,
            clock,
            pace,
            accounts,
        }
    }

    /// The credentials for a service: the keys the workspace connected it with, else an account. One that needs a key
    /// and has none cannot be called.
    fn credentials(&self, request: &RunRequest) -> Result<Credentials, CallError> {
        if !request.keys.is_empty() {
            let keys = request.keys.iter();
            let credentials = keys.fold(Credentials::default(), |credentials, (field, key)| {
                credentials.with(field, key.reveal())
            });
            return Ok(credentials);
        }
        let provider = &request.provider;
        if let Some(credentials) = self.accounts.get(&provider.id) {
            return Ok(credentials.clone());
        }
        if provider.access.way == AccessWay::None
            || provider.access.optional
            || takes_no_key(provider)
        {
            return Ok(Credentials::default());
        }
        let log = format!("the workspace has no connection for {}", provider.id);
        Err(CallError::halt(KEY_REFUSED, log))
    }

    fn room(&self, provider: &Provider) -> Result<Running, CallError> {
        let now = self.clock.now();
        let started = self.pace.start(&provider.id, provider.pace.as_ref(), now);
        started.map_err(|wait| {
            let log = format!("{} takes no more calls for {wait} seconds", provider.id);
            let mut error = CallError::permanent(TOO_MANY_REQUESTS, log);
            error.wait_seconds = Some(wait);
            error
        })
    }

    /// Room for the call that fetches the result of work. The question whether the work is done has just taken a place,
    /// so this one waits for its own, as long as the caller has time.
    async fn room_soon(&self, call: &Call, provider: &Provider) -> Result<Running, CallError> {
        let mut left = self.time_left(call);
        loop {
            let refused = match self.room(provider) {
                Ok(running) => return Ok(running),
                Err(refused) => refused,
            };
            let wait = Duration::from_secs(refused.wait_seconds.unwrap_or(1).max(1));
            if wait >= left {
                return Err(refused);
            }
            tokio::time::sleep(wait).await;
            left = left.saturating_sub(wait);
        }
    }

    fn time_left(&self, call: &Call) -> Duration {
        let left = call.deadline - self.clock.now();
        Duration::try_from(left).unwrap_or(Duration::ZERO)
    }

    async fn sent(
        &self,
        call: &Call,
        request: &RunRequest,
        tool: &PreparedTool,
        scope: &Value,
        made: ever_pinler_tool_template::Call,
    ) -> Result<(Sent, Credentials), CallError> {
        let credentials = self.credentials(request)?;
        let _running = self.room(&request.provider)?;
        self.sent_with(call, credentials, tool, scope, made).await
    }

    /// Sends a call that has its credentials and its place.
    async fn sent_with(
        &self,
        call: &Call,
        credentials: Credentials,
        tool: &PreparedTool,
        scope: &Value,
        made: ever_pinler_tool_template::Call,
    ) -> Result<(Sent, Credentials), CallError> {
        let wire = Wire {
            outbound: &self.outbound,
            tool,
            scope,
            credentials: &credentials,
            time_left: self.time_left(call),
        };
        let sent = send(&wire, made).await?;
        Ok((sent, credentials))
    }
}

/// Whether a connection may leave every key of the service empty, as for a server a person runs that lets anyone read.
fn takes_no_key(provider: &Provider) -> bool {
    let fields = &provider.access.fields;
    let mut keys = fields.iter().filter(|field| field.secret);
    !fields.is_empty() && keys.all(|field| field.optional)
}

/// What the service sent, when the request asked to keep it.
fn raw_of(request: &RunRequest, sent: &Sent) -> Option<Value> {
    let ever_pinler_tool_template::Payload::Text(text) = &sent.received.body else {
        return None;
    };
    let kept = serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.clone()));
    request.keep_raw.then_some(kept)
}

/// The answer of long work that has no result. When nothing was found, the price of the tool says what that costs.
fn no_result(
    (tool, scope, place): (&PreparedTool, &Value, &Place),
    outcome: Outcome,
    sent: &Sent,
    credentials: &Credentials,
) -> Answer<RunAnswer> {
    let reading = match outcome {
        Outcome::Nothing => tool.reading(scope, place, &sent.received),
        outcome => Reading {
            outcome,
            cost: Cost::free(),
        },
    };
    answered(reading, None, sent.calls, credentials, false)
}

#[async_trait]
impl ToolRunner for HttpRunner {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        let (tool, scope) = prepare(&request)?;
        Ok(priced(&tool, &scope))
    }

    async fn run(&self, call: &Call, request: RunRequest) -> Answer<RunAnswer> {
        let (tool, scope) = prepare(&request)?;
        let made = tool
            .call(&scope, &request.place)
            .map_err(|error| refused(&error))?;
        let (sent, credentials) = self.sent(call, &request, &tool, &scope, made).await?;
        if tool.waits() {
            let asked = (&tool, &scope, &request.place);
            return match tool.started(&sent.received) {
                Ok(work) => Ok(working(&tool, work, sent.calls)),
                Err(outcome) => no_result(asked, *outcome, &sent, &credentials),
            };
        }
        let reading = tool.reading(&scope, &request.place, &sent.received);
        let whole = request.keep_raw;
        answered(
            reading,
            raw_of(&request, &sent),
            sent.calls,
            &credentials,
            whole,
        )
    }

    async fn poll(&self, call: &Call, request: PollRequest) -> Answer<RunAnswer> {
        let run = &request.run;
        let (tool, scope) = prepare(run)?;
        let made = tool
            .poll(&scope, &request.work)
            .map_err(|error| refused(&error))?;
        let (polled, credentials) = self.sent(call, run, &tool, &scope, made).await?;
        match tool.progress(&polled.received) {
            Ok(Work::Going) => Ok(working(&tool, request.work, polled.calls)),
            Ok(Work::Failed) => Err(CallError::permanent(
                WORK_FAILED,
                "the service says the work failed",
            )),
            Ok(Work::Done) => {
                let result = tool
                    .result(&scope, &request.work)
                    .map_err(|error| refused(&error))?;
                let (sent, calls) = if let Some(made) = result {
                    let _running = self.room_soon(call, &run.provider).await?;
                    let fetched = self.sent_with(call, credentials.clone(), &tool, &scope, made);
                    let (sent, _) = fetched.await?;
                    let calls = sent.calls + polled.calls;
                    (sent, calls)
                } else {
                    let calls = polled.calls;
                    (polled, calls)
                };
                let reading = tool.reading(&scope, &run.place, &sent.received);
                answered(
                    reading,
                    raw_of(run, &sent),
                    calls,
                    &credentials,
                    run.keep_raw,
                )
            }
            Err(outcome) => {
                let asked = (&tool, &scope, &run.place);
                no_result(asked, *outcome, &polled, &credentials)
            }
        }
    }
}
