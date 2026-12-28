// SPDX-License-Identifier: Apache-2.0
//! The tools of the tool server for a module of the same process: the same list and the same calls, with the session of
//! the request that asks, as for the chat, or with the pass of a run.

use axum::http::request::Parts;
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::{ApiResult, FromBrowser, RunPass, outside_its_list};
use ever_pinler_module_api::{AgentTool, AgentTools, OfferedTool, ToolAnswer};
use serde_json::{Map, Value};

use crate::ToolServer;
use crate::answer::failure;
use crate::call::Sender;

#[async_trait]
impl AgentTools for ToolServer {
    /// A browser reaches only the operations a page of the app calls, so the others are not offered to it.
    async fn offered(&self, caller: &Principal, sent: &Parts) -> ApiResult<Vec<OfferedTool>> {
        let from_browser = sent.extensions.get::<FromBrowser>().is_some();
        let visible = self.visible(caller).await?;
        let reachable = visible
            .into_iter()
            .filter(|tool| !from_browser || for_browser(tool));
        Ok(reachable.map(offered).collect())
    }

    async fn call(
        &self,
        name: &str,
        input: Map<String, Value>,
        caller: &Principal,
        sent: &Parts,
    ) -> ToolAnswer {
        // The request carries the session of a person, and the guard would see that person. A run has its pass.
        if caller.works_for().is_some() {
            return answer_of(&failure(&outside_its_list().message));
        }
        let result = self
            .call_for(name, input, (caller, sent), Sender::Api)
            .await;
        answer_of(&result)
    }

    async fn offered_to_run(&self, pass: &RunPass) -> ApiResult<Vec<OfferedTool>> {
        let caller = self.provider.resolve_run(pass).await?;
        let visible = self.visible(&caller).await?;
        let opened = visible
            .into_iter()
            .filter(|tool| pass.opens(&tool.note.name));
        Ok(opened.map(offered).collect())
    }

    async fn call_in_run(
        &self,
        name: &str,
        input: Map<String, Value>,
        pass: &RunPass,
    ) -> ToolAnswer {
        answer_of(&self.call_with(name, input, pass).await)
    }
}

fn for_browser(tool: &AgentTool) -> bool {
    tool.access.browser
}

fn offered(tool: &AgentTool) -> OfferedTool {
    OfferedTool {
        name: tool.note.name.to_string(),
        module: tool.module.clone(),
        description: tool.description.clone(),
        input: tool.input.clone(),
        hints: tool.hints,
        priced_by: tool.note.priced_by.as_ref().map(ToString::to_string),
        decision: tool.note.decision.clone(),
        change: tool.note.change.clone(),
        outside_text: tool.note.may_hold_outside_text(),
    }
}

/// The text of a result, and the JSON it holds when it holds some.
fn answer_of(result: &Value) -> ToolAnswer {
    let failed = result.get("isError") == Some(&Value::Bool(true));
    let parts = result.get("content").and_then(Value::as_array);
    let texts = parts.into_iter().flatten();
    let texts = texts.filter_map(|part| part.get("text").and_then(Value::as_str));
    let text = texts.collect::<Vec<_>>().join("\n");
    let value = serde_json::from_str(&text).ok().filter(|_| !failed);
    ToolAnswer {
        failed,
        text,
        value,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::answer::success;

    #[test]
    fn a_result_gives_its_text_and_the_json_in_it() {
        let worked = answer_of(&success("{\"id\":\"a\"}"));
        assert!(!worked.failed);
        assert_eq!(worked.value, Some(json!({ "id": "a" })));
        let plain = answer_of(&success("Done."));
        assert_eq!((plain.text.as_str(), plain.value), ("Done.", None));
        let refused = answer_of(&failure("Run was not found."));
        assert!(refused.failed);
        assert_eq!(refused.text, "Run was not found.");
    }
}
