// SPDX-License-Identifier: Apache-2.0
//! Runs described tools from the examples of a catalog, without any network.
//!
//! A run whose input is the input of an example of its tool gets the answer that example shows, read by the same engine as
//! a real call, so its price, its pages, nothing found and its failures behave as they would. Any other input finds
//! nothing. The plugin carries the fake mark, so a hosted server refuses to start with it.

use std::sync::Arc;

use ever_pinler_catalog_api::{Catalog, Example};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_tool_runner_api::{
    Outcome, PollRequest, Priced, RunAnswer, RunRequest, ToolRunner, WORK_FAILED,
};
use ever_pinler_tool_template::runner::{answered, prepare, priced, refused, working};
use ever_pinler_tool_template::{Credentials, Payload, PreparedTool, Received, Work};
use serde_json::Value;

/// The plugin, with the catalog whose examples it answers from.
#[derive(Debug, Clone)]
pub struct ToolsFake {
    catalog: Arc<Catalog>,
}

impl ToolsFake {
    /// The fake that answers from the examples of this catalog.
    #[must_use]
    pub fn new(catalog: Catalog) -> Self {
        Self {
            catalog: Arc::new(catalog),
        }
    }

    /// Its runner.
    #[must_use]
    pub fn runner(&self) -> Arc<dyn ToolRunner> {
        Arc::new(FakeRunner {
            catalog: Arc::clone(&self.catalog),
        })
    }
}

#[async_trait]
impl Plugin for ToolsFake {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.tools.fake"),
            "Example tools",
            "Runs described tools from the examples of the catalog, for tests and demonstrations.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn ToolRunner>()
        .fake()
    }

    fn register(&self, registrar: &mut Registrar) {
        let catalog = Arc::clone(&self.catalog);
        registrar.provide::<dyn ToolRunner>(move |_| {
            Ok(Arc::new(FakeRunner {
                catalog: Arc::clone(&catalog),
            }))
        });
    }
}

struct FakeRunner {
    catalog: Arc<Catalog>,
}

impl FakeRunner {
    /// The example of the tool with the same input.
    fn example_for(&self, request: &RunRequest) -> Option<&Example> {
        let tool = &request.tool;
        let paths = [&tool.example, &tool.empty_example].into_iter().flatten();
        let mut examples = paths.filter_map(|path| self.catalog.examples.get(path));
        examples.find(|example| example.input == request.input)
    }
}

fn received(status: Option<u16>, body: Option<&Value>) -> Received {
    Received {
        status: status.unwrap_or(200),
        headers: Vec::new(),
        body: Payload::Value(body.cloned().unwrap_or(Value::Null)),
    }
}

fn nothing() -> RunAnswer {
    RunAnswer {
        outcome: Outcome::Nothing,
        cost: ever_pinler_catalog_api::Cost::free(),
        calls: 1,
    }
}

/// The answer of an example that holds the result.
fn result(
    tool: &PreparedTool,
    scope: &Value,
    request: &RunRequest,
    example: &Example,
) -> Answer<RunAnswer> {
    let answer = received(example.status, example.answer.as_ref());
    let reading = tool.reading(scope, &request.place, &answer);
    let raw = example.answer.clone().filter(|_| request.keep_raw);
    answered(reading, raw, 1, &Credentials::default(), request.keep_raw)
}

#[async_trait]
impl ToolRunner for FakeRunner {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        let (tool, scope) = prepare(&request)?;
        Ok(priced(&tool, &scope))
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunAnswer> {
        let (tool, scope) = prepare(&request)?;
        tool.call(&scope, &request.place)
            .map_err(|error| refused(&error))?;
        let Some(example) = self.example_for(&request) else {
            return Ok(nothing());
        };
        if !tool.waits() {
            return result(&tool, &scope, &request, example);
        }
        let started = received(Some(202), example.started.as_ref());
        match tool.started(&started) {
            Ok(work) => Ok(working(&tool, work, 1)),
            Err(outcome) => {
                let reading = ever_pinler_tool_template::Reading {
                    outcome: *outcome,
                    cost: ever_pinler_catalog_api::Cost::free(),
                };
                answered(reading, None, 1, &Credentials::default(), request.keep_raw)
            }
        }
    }

    async fn poll(&self, _: &Call, request: PollRequest) -> Answer<RunAnswer> {
        let (tool, scope) = prepare(&request.run)?;
        let Some(example) = self.example_for(&request.run) else {
            return Ok(nothing());
        };
        let polled = example.polled.as_ref().or(example.answer.as_ref());
        match tool.progress(&received(None, polled)) {
            Ok(Work::Done) => result(&tool, &scope, &request.run, example),
            Ok(Work::Going) => Ok(working(&tool, request.work, 1)),
            Ok(Work::Failed) => Err(CallError::permanent(WORK_FAILED, "the work failed")),
            Err(outcome) => {
                let reading = ever_pinler_tool_template::Reading {
                    outcome: *outcome,
                    cost: ever_pinler_catalog_api::Cost::free(),
                };
                let whole = request.run.keep_raw;
                answered(reading, None, 1, &Credentials::default(), whole)
            }
        }
    }
}
