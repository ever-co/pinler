// SPDX-License-Identifier: Apache-2.0
//! The tools of the installation for a module that lets a model work in the place of a person, such as the chat.
//!
//! The server fills the slot once the tool server stands, and puts it on every request of the API. A call goes to the
//! API of the same process with the credential of the request that asks for it, so the caller keeps their own rights:
//! the guard, the limits, the budgets and the records are those of any other call.
//!
//! A run of an assistant has no request that asks. It calls with the pass of its step ([`RunPass`]), which opens less than
//! the rights of its person: the tools a run may use unattended, those its step names, in its own project.

use std::sync::{Arc, OnceLock, Weak};

use axum::http::request::Parts;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Principal;
use ever_pinler_http::{ApiResult, RunPass, outside_its_list};
use ever_pinler_plugin_api::decision::Decision;
use ever_pinler_plugin_api::tool::ToolHints;
use serde_json::{Map, Value};

/// A tool a caller may use, as a model reads it.
#[derive(Debug, Clone, PartialEq)]
pub struct OfferedTool {
    /// Its name.
    pub name: String,
    /// The module it belongs to.
    pub module: ModuleId,
    /// What it does.
    pub description: String,
    /// The JSON schema of its input: one flat object.
    pub input: Value,
    /// The marks it carries.
    pub hints: ToolHints,
    /// The tool that says what a call costs, from the same input, when this one spends money.
    pub priced_by: Option<String>,
    /// What a call decides in the name of a person, when it does.
    pub decision: Option<Decision>,
    /// The record a call changes, as a person sees it when the call waits although it runs at once otherwise.
    pub change: Option<Decision>,
    /// Whether its answer may hold a text somebody outside wrote.
    pub outside_text: bool,
}

impl OfferedTool {
    /// Whether a person says yes before it runs: it stands for their word, it spends money, or it changes something and
    /// may reach beyond Pinler or not be brought back. A mark the tool leaves out counts the careful way, as the protocol of tools reads it, so
    /// only a tool that says it stays inside Pinler and destroys nothing runs at once. Words a tool result carries can
    /// steer a model, never this.
    #[must_use]
    pub fn asks_first(&self) -> bool {
        if self.decision.is_some() || self.priced_by.is_some() {
            return true;
        }
        if self.hints.read_only == Some(true) {
            return false;
        }
        self.may_reach_out() || self.hints.destructive != Some(false)
    }

    /// Whether a call may change something. A tool that does not say counts as one that does.
    #[must_use]
    pub fn may_change(&self) -> bool {
        self.hints.read_only != Some(true)
    }

    /// Whether a call may reach beyond Pinler, such as open a page. A tool that does not say counts as one that does.
    #[must_use]
    pub fn may_reach_out(&self) -> bool {
        self.hints.open_world != Some(false)
    }
}

/// What a call of a tool gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolAnswer {
    /// Whether it failed. The text then says why.
    pub failed: bool,
    /// The text an agent reads.
    pub text: String,
    /// The answer of the operation as JSON, when it had one.
    pub value: Option<Value>,
}

/// The tools of the installation, for one caller at a time.
#[async_trait]
pub trait AgentTools: Send + Sync {
    /// The tools this caller may use with the credential of the request `sent`, in the modules its workspace switched on.
    async fn offered(&self, caller: &Principal, sent: &Parts) -> ApiResult<Vec<OfferedTool>>;

    /// Calls a tool with the credential of the request `sent`, for the person or the program that sent it. An assistant is
    /// refused: it has a pass of its own and never the session of a person. Every failure is an answer, never an error.
    async fn call(
        &self,
        name: &str,
        input: Map<String, Value>,
        caller: &Principal,
        sent: &Parts,
    ) -> ToolAnswer;

    /// The tools the step of a run may use now, with the role its person has at this moment. None where no run works.
    async fn offered_to_run(&self, _pass: &RunPass) -> ApiResult<Vec<OfferedTool>> {
        Ok(Vec::new())
    }

    /// Calls a tool in a run, with its pass and nothing else. An input for the project may be left out: it is the one of
    /// the run. Every failure is an answer, never an error.
    async fn call_in_run(
        &self,
        _name: &str,
        _input: Map<String, Value>,
        _pass: &RunPass,
    ) -> ToolAnswer {
        ToolAnswer {
            failed: true,
            text: outside_its_list().message,
            value: None,
        }
    }
}

/// Where the server puts the tools once they stand. A copy shares them. Empty in a test that builds no tool server.
///
/// It holds them weakly: the tools call the API, whose every request carries this slot, so a strong hold would keep
/// both alive after the server stopped. Whoever fills it keeps the tools for as long as they serve.
#[derive(Clone, Default)]
pub struct AgentToolsSlot(Arc<OnceLock<Weak<dyn AgentTools>>>);

impl AgentToolsSlot {
    /// Puts the tools in. The first ones stay.
    pub fn fill(&self, tools: &Arc<dyn AgentTools>) {
        let _ = self.0.set(Arc::downgrade(tools));
    }

    /// The tools, while they are in and their holder keeps them.
    #[must_use]
    pub fn tools(&self) -> Option<Arc<dyn AgentTools>> {
        self.0.get()?.upgrade()
    }

    /// The tools on a request of the API.
    #[must_use]
    pub fn of(parts: &Parts) -> Option<Arc<dyn AgentTools>> {
        parts.extensions.get::<Self>()?.tools()
    }
}

impl std::fmt::Debug for AgentToolsSlot {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let filled = self.tools().is_some();
        formatter
            .debug_struct("AgentToolsSlot")
            .field("filled", &filled)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(hints: ToolHints) -> OfferedTool {
        OfferedTool {
            name: "a_tool".to_owned(),
            module: ModuleId::from_static("toolbox"),
            description: "Does a thing.".to_owned(),
            input: serde_json::json!({ "type": "object" }),
            hints,
            priced_by: None,
            decision: None,
            change: None,
            outside_text: true,
        }
    }

    #[test]
    fn a_tool_that_may_spend_or_destroy_asks_first() {
        assert!(!tool(ToolHints::reads()).asks_first());
        assert!(!tool(ToolHints::reads().open_world(true)).asks_first());
        let inside = ToolHints::writes().open_world(false);
        assert!(!tool(inside.destructive(false)).asks_first());
        assert!(
            tool(inside).asks_first(),
            "a tool that may destroy, as it does not say"
        );
        assert!(tool(ToolHints::writes()).asks_first());
        assert!(tool(ToolHints::writes().open_world(true)).asks_first());
        assert!(tool(ToolHints::writes().destructive(true)).asks_first());
        let mut priced = tool(inside.destructive(false));
        priced.priced_by = Some("price_tool".to_owned());
        assert!(priced.asks_first(), "a tool that spends money");
    }

    #[test]
    fn a_decision_of_a_person_asks_first_whatever_the_marks_say() {
        let inside = ToolHints::writes().open_world(false).destructive(false);
        for hints in [inside, ToolHints::reads(), ToolHints::default()] {
            let mut approves = tool(hints);
            approves.decision = Some(Decision::new("Approves this entry."));
            assert!(approves.asks_first(), "{hints:?}");
        }
    }

    struct NoTools;

    #[async_trait]
    impl AgentTools for NoTools {
        async fn offered(&self, _caller: &Principal, _sent: &Parts) -> ApiResult<Vec<OfferedTool>> {
            Ok(Vec::new())
        }

        async fn call(
            &self,
            name: &str,
            _input: Map<String, Value>,
            _caller: &Principal,
            _sent: &Parts,
        ) -> ToolAnswer {
            ToolAnswer {
                failed: true,
                text: format!("No tool {name}."),
                value: None,
            }
        }
    }

    #[test]
    fn an_empty_slot_has_no_tools_and_keeps_the_first_it_gets() {
        let slot = AgentToolsSlot::default();
        assert!(slot.tools().is_none());
        assert!(format!("{slot:?}").contains("false"));
        let first: Arc<dyn AgentTools> = Arc::new(NoTools);
        let second: Arc<dyn AgentTools> = Arc::new(NoTools);
        slot.clone().fill(&first);
        slot.fill(&second);
        let kept = slot.tools().expect("the tools");
        assert!(Arc::ptr_eq(&kept, &first));
    }

    #[test]
    fn the_slot_lets_the_tools_go_with_their_holder() {
        let slot = AgentToolsSlot::default();
        let tools: Arc<dyn AgentTools> = Arc::new(NoTools);
        slot.fill(&tools);
        assert!(slot.tools().is_some());
        drop(tools);
        assert!(
            slot.tools().is_none(),
            "a request keeps no tools of a stopped server"
        );
    }
}
