// SPDX-License-Identifier: Apache-2.0
//! The runner: picks the tool by the name of its file and gives its answer in the shape of the job.

use std::sync::Arc;

use ever_pinler_catalog_api::{Cost, Runs};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_tool_runner_api::{
    Found, INPUT_REFUSED, Outcome, PollRequest, Priced, REFUSED, RunAnswer, RunRequest, ToolRunner,
};
use serde_json::Value;

use crate::precheck::{Lists, precheck};

/// The longest a run may take: the lookups of a long list.
const LONGEST_SECONDS: u64 = 30;

/// Runs the email tools through the guarded client.
pub struct EmailRunner {
    outbound: Arc<dyn Outbound>,
}

impl std::fmt::Debug for EmailRunner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EmailRunner")
            .finish_non_exhaustive()
    }
}

impl EmailRunner {
    /// A runner over this client.
    #[must_use]
    pub fn new(outbound: Arc<dyn Outbound>) -> Self {
        Self { outbound }
    }
}

/// Checks that the request names the one tool of this plugin.
fn checked(request: &RunRequest) -> Result<(), CallError> {
    let is_precheck = request.tool.id == format!("{}.precheck", request.provider.id);
    if is_precheck && request.tool.runs == Runs::Native {
        return Ok(());
    }
    let log = format!("the email tools have no native tool {}", request.tool.id);
    Err(CallError::permanent(REFUSED, log))
}

/// The addresses of the input field `emails`.
fn emails_in(request: &RunRequest) -> Result<Vec<String>, CallError> {
    let given = request.input.get("emails").and_then(Value::as_array);
    let texts = given.map(|list| {
        list.iter()
            .map(|one| one.as_str().map(str::to_owned))
            .collect()
    });
    let texts: Option<Vec<String>> = texts.flatten();
    texts.filter(|list| !list.is_empty()).ok_or_else(|| {
        let error = CallError::permanent(INPUT_REFUSED, "emails is no list of texts");
        error.person("Give a list of email addresses.")
    })
}

#[async_trait]
impl ToolRunner for EmailRunner {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        checked(&request)?;
        Ok(Priced {
            most: Cost::free(),
            waits: false,
            longest_seconds: LONGEST_SECONDS,
        })
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunAnswer> {
        checked(&request)?;
        let emails = emails_in(&request)?;
        let lists = Lists::of(&request.provider);
        let (rows, calls) = precheck(&*self.outbound, &emails, &lists).await;
        let count = u64::try_from(rows.len()).unwrap_or(u64::MAX);
        let found = Found {
            job: Some(Value::Array(rows)),
            rows: Some(count),
            total: None,
            next: None,
            raw: None,
        };
        Ok(RunAnswer {
            outcome: Outcome::Found(found),
            cost: Cost::free(),
            calls,
        })
    }

    async fn poll(&self, _: &Call, request: PollRequest) -> Answer<RunAnswer> {
        let log = format!("{} does no long work", request.run.tool.id);
        Err(CallError::permanent(REFUSED, log))
    }
}
