// SPDX-License-Identifier: Apache-2.0
//! The seam of the tools of a tool server: the price from the tool file, the run through one session.

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_catalog_api::{AccessWay, Runs};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_tool_runner_api::{
    KEY_REFUSED, PollRequest, Priced, REFUSED, RunAnswer, RunRequest, ToolRunner,
};
use ever_pinler_tool_template::runner::{answered, prepare, priced, refused};
use ever_pinler_tool_template::{Credentials, Payload, Received};

use crate::session::Session;

/// A runner with the credentials of each service it has an account for, by the id of the service.
pub struct McpRunner {
    outbound: Arc<dyn Outbound>,
    accounts: BTreeMap<String, Credentials>,
}

impl std::fmt::Debug for McpRunner {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("McpRunner").finish_non_exhaustive()
    }
}

impl McpRunner {
    /// A runner that calls through this client.
    #[must_use]
    pub fn new(outbound: Arc<dyn Outbound>, accounts: BTreeMap<String, Credentials>) -> Self {
        Self { outbound, accounts }
    }

    /// The credentials for a service: the keys the workspace connected it with, else an account. One that needs an
    /// account and has none cannot be called.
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
        if provider.access.way == AccessWay::None || provider.access.optional {
            return Ok(Credentials::default());
        }
        let log = format!("the workspace has no connection for {}", provider.id);
        Err(CallError::halt(KEY_REFUSED, log))
    }
}

/// The name of the tool on the server, for a tool this plugin runs.
fn name_on_server(request: &RunRequest) -> Result<String, CallError> {
    let named = request
        .tool
        .request
        .as_ref()
        .and_then(|asked| asked.call.clone());
    match (request.tool.runs, named) {
        (Runs::Mcp, Some(name)) if !name.is_empty() => Ok(name),
        _ => {
            let log = format!("{} is no tool of a tool server", request.tool.id);
            Err(CallError::permanent(REFUSED, log))
        }
    }
}

#[async_trait]
impl ToolRunner for McpRunner {
    async fn price(&self, _: &Call, request: RunRequest) -> Answer<Priced> {
        name_on_server(&request)?;
        let (tool, scope) = prepare(&request)?;
        Ok(priced(&tool, &scope))
    }

    async fn run(&self, _: &Call, request: RunRequest) -> Answer<RunAnswer> {
        let name = name_on_server(&request)?;
        let (tool, scope) = prepare(&request)?;
        let mut made = tool
            .call(&scope, &request.place)
            .map_err(|error| refused(&error))?;
        let credentials = self.credentials(&request)?;
        tool.sign(&mut made, &credentials)
            .map_err(|error| refused(&error))?;
        let mut session = Session::new(&self.outbound, &made, tool.longest_call(), &credentials);
        session.open().await?;
        let result = session.run(&name, &request.input).await?;
        let raw = request.keep_raw.then(|| result.clone());
        let received = Received {
            status: 200,
            headers: Vec::new(),
            body: Payload::Value(result),
        };
        let reading = tool.reading(&scope, &request.place, &received);
        // A tool server is always one a workspace runs itself: the toolbox leaves those of the shared catalog out.
        answered(reading, raw, session.calls(), &credentials, true)
    }

    async fn poll(&self, _: &Call, _: PollRequest) -> Answer<RunAnswer> {
        let log = "a tool of a tool server gives its answer in the same call";
        Err(CallError::permanent(REFUSED, log))
    }
}
