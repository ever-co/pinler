// SPDX-License-Identifier: Apache-2.0
//! The runner: picks the tool by the name of its file and gives its answer in the shape of the job.

use std::sync::Arc;

use ever_pinler_catalog_api::{Cost, Runs};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_tool_runner_api::{
    BROKEN_ANSWER, Found, Outcome, PollRequest, Priced, REFUSED, RunAnswer, RunRequest, ToolRunner,
};
use ever_pinler_tool_template::{Budget, OnWrongType, Shape};
use serde_json::Value;

use crate::mail;
use crate::name::domain_in;
use crate::registration::{Registries, look_up};

/// The longest a run may take: two calls of ten seconds.
const LONGEST_SECONDS: u64 = 20;

/// The tools of the plugin, by the name of their file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Registration,
    MailHealth,
}

/// Runs the domain tools through the guarded client.
pub struct DomainRunner {
    outbound: Arc<dyn Outbound>,
    clock: Arc<dyn Clock>,
    registries: Arc<Registries>,
}

impl std::fmt::Debug for DomainRunner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DomainRunner")
            .finish_non_exhaustive()
    }
}

impl DomainRunner {
    /// A runner that keeps the list of registries in `registries`.
    #[must_use]
    pub fn new(
        outbound: Arc<dyn Outbound>,
        clock: Arc<dyn Clock>,
        registries: Arc<Registries>,
    ) -> Self {
        Self {
            outbound,
            clock,
            registries,
        }
    }

    async fn found(
        &self,
        tool: Tool,
        request: &RunRequest,
    ) -> Result<(Option<Value>, u32), CallError> {
        let domain = domain_in(&request.input)?;
        match tool {
            Tool::Registration => {
                let now = self.clock.now();
                let origin = &request.provider.origin;
                let looked =
                    look_up(&*self.outbound, &self.registries, origin, &domain, now).await?;
                Ok((looked.found, looked.calls))
            }
            Tool::MailHealth => {
                let selector = request.input.get("selector").and_then(Value::as_str);
                let checked = mail::check(&*self.outbound, &domain, selector).await?;
                Ok((checked.found, checked.calls))
            }
        }
    }
}

/// The tool a request names, when it is one of this plugin.
fn tool_of(request: &RunRequest) -> Result<Tool, CallError> {
    let prefix = format!("{}.", request.provider.id);
    let name = request.tool.id.strip_prefix(&prefix).unwrap_or_default();
    let tool = match name {
        "registration" => Tool::Registration,
        "mail-health" => Tool::MailHealth,
        _ => {
            let log = format!("the domain tools have no tool {}", request.tool.id);
            return Err(CallError::permanent(REFUSED, log));
        }
    };
    if request.tool.runs != Runs::Native {
        let log = format!("{} is not marked runs: native", request.tool.id);
        return Err(CallError::permanent(REFUSED, log));
    }
    Ok(tool)
}

/// The answer in the shape of the job: as the plugin found it, or as the file's `answer.job` reads it.
fn in_shape(request: &RunRequest, found: Value) -> Result<Option<Value>, CallError> {
    let Some(job) = &request.tool.answer.job else {
        return Ok(Some(found));
    };
    let wrong = |error: &dyn std::fmt::Display| {
        let log = format!("{}: answer.job: {error}", request.tool.id);
        CallError::permanent(BROKEN_ANSWER, log)
    };
    let shape = Shape::of_answer(job).map_err(|error| wrong(&error))?;
    let made = shape.make(&found, OnWrongType::Skip, &Budget::default());
    made.map_err(|error| wrong(&error))
}

#[async_trait]
impl ToolRunner for DomainRunner {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        tool_of(&request)?;
        Ok(Priced {
            most: Cost::free(),
            waits: false,
            longest_seconds: LONGEST_SECONDS,
        })
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunAnswer> {
        let tool = tool_of(&request)?;
        let (found, calls) = self.found(tool, &request).await?;
        let found = found
            .map(|found| in_shape(&request, found))
            .transpose()?
            .flatten();
        let outcome = match found {
            Some(job) => Outcome::Found(Found {
                job: Some(job),
                rows: None,
                total: None,
                next: None,
                raw: None,
            }),
            None => Outcome::Nothing,
        };
        Ok(RunAnswer {
            outcome,
            cost: Cost::free(),
            calls,
        })
    }

    async fn poll(&self, _: &Call, request: PollRequest) -> Answer<RunAnswer> {
        let log = format!("{} does no long work", request.run.tool.id);
        Err(CallError::permanent(REFUSED, log))
    }
}
