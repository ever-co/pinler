// SPDX-License-Identifier: Apache-2.0
//! The pass of a run: what stands in the place of a credential while a model works and nobody sits there.
//!
//! A pass is a value of the process. No header, cookie or body stands for one, so nobody outside can send it: it travels
//! in the extensions of a request that the process makes itself. The guard finds out at every call who the person is by
//! then, and asks the rule of the operation with their role of that moment.
//!
//! It opens three things and nothing else: the tools a run may use unattended (`unattended.txt`, a list a person reads),
//! of these only the ones its step names, and with them only its own project.

use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock};

use ever_pinler_core::id::{AssistantId, AssistantRunId, PersonId, WorkspaceId};
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::{Caller, Principal, WorksFor, Workspace};
use ever_pinler_core::problem::Problem;
use ever_pinler_plugin_api::tool::ToolPolicy;
use uuid::Uuid;

use crate::operations::Operation;

/// The tools a run may use while nobody sits there, one to a line. A line that begins with `#` says why others are not
/// there. A tool that stands in no line is closed to every run, so a new one is closed until somebody has read it.
const UNATTENDED: &str = include_str!("unattended.txt");
/// What every address inside a project begins with.
const PROJECTS: &str = "/v1/projects/";
/// The code of a refusal for a tool the run does not have.
pub const OUTSIDE_ITS_LIST: &str = "outside_its_list";

/// The names of [`UNATTENDED`], in the order of the file.
pub fn unattended_tools() -> impl Iterator<Item = &'static str> {
    let lines = UNATTENDED.lines().map(str::trim);
    lines.filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn is_unattended(tool: &ToolName) -> bool {
    static NAMES: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| unattended_tools().collect());
    NAMES.contains(tool.as_str())
}

/// Whom a run works for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunFor {
    /// The one owner of an installation without accounts.
    LocalOwner,
    /// Somebody who signs in. Whether they still work in the workspace, and with which role, is asked at every call.
    Person(PersonId),
}

/// What a run is, for [`RunPass::issue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOfRun {
    /// The workspace it works in.
    pub workspace: WorkspaceId,
    /// The project it works on.
    pub project: Uuid,
    /// The assistant. Absent for a run without one, such as a step of an automation.
    pub assistant: Option<AssistantId>,
    /// The run.
    pub run: AssistantRunId,
    /// The number of the step that calls.
    pub step: u16,
    /// Whom it works for.
    pub works_for: RunFor,
    /// The tools this step may call. One that no run may use unattended is left out.
    pub tools: BTreeSet<ToolName>,
}

/// The pass of one step of a run.
///
/// Its fields are private and no text becomes one, so the only way to have one is [`RunPass::issue`], and
/// `tools/check-proof-makers.mjs` names who may call that.
///
/// ```compile_fail
/// # use ever_pinler_http::{RunPass, StepOfRun};
/// # fn pass(step: StepOfRun) -> RunPass {
/// RunPass(std::sync::Arc::new(step))
/// # }
/// ```
///
/// ```compile_fail
/// # use ever_pinler_http::RunPass;
/// let pass: RunPass = serde_json::from_str("{}").expect("a pass");
/// ```
#[derive(Debug, Clone)]
pub struct RunPass(Arc<StepOfRun>);

impl RunPass {
    /// The pass of this step. A plan can only narrow what a run may do: a tool that is not in the list of tools for runs
    /// is not in the pass either, whoever named it.
    #[must_use]
    pub fn issue(mut step: StepOfRun) -> Self {
        step.tools.retain(is_unattended);
        Self(Arc::new(step))
    }

    /// The workspace the run works in.
    #[must_use]
    pub fn workspace(&self) -> WorkspaceId {
        self.0.workspace
    }

    /// The project the run works on.
    #[must_use]
    pub fn project(&self) -> Uuid {
        self.0.project
    }

    /// The run.
    #[must_use]
    pub fn run(&self) -> AssistantRunId {
        self.0.run
    }

    /// The number of the step that calls.
    #[must_use]
    pub fn step(&self) -> u16 {
        self.0.step
    }

    /// Whom the run works for.
    #[must_use]
    pub fn works_for(&self) -> RunFor {
        self.0.works_for
    }

    /// Whether this step may call the tool.
    #[must_use]
    pub fn opens(&self, tool: &ToolName) -> bool {
        self.0.tools.contains(tool)
    }

    /// Whether the run may call this operation at this address. The guard asks it before anything else, also before the
    /// rule of the operation: the role of the person says what they may do, and a run of an owner may do far less.
    pub fn admits(&self, operation: &Operation, address: &str) -> Result<(), Problem> {
        let ToolPolicy::Tool(note) = &operation.policy.tool else {
            return Err(outside_its_list());
        };
        if !self.opens(&note.name) {
            return Err(outside_its_list());
        }
        // An address outside a project says nothing about whose record it is, so no run gets there.
        let project = address
            .strip_prefix(PROJECTS)
            .and_then(|rest| rest.split('/').next())
            .ok_or_else(outside_its_list)?;
        if Uuid::try_parse(project) == Ok(self.0.project) {
            return Ok(());
        }
        Err(Problem::not_found("Project was not found."))
    }

    /// The caller of this run, once whoever knows it said who it works for at this moment.
    #[must_use]
    pub fn caller(&self, workspace: Workspace, works_for: WorksFor) -> Principal {
        Principal {
            workspace,
            caller: Caller::Assistant {
                assistant: self.0.assistant,
                run: self.0.run,
                works_for,
            },
        }
    }
}

/// The run asked for something that is not on its list.
#[must_use]
pub fn outside_its_list() -> Problem {
    let sentence = "The assistant may not do this. It is not on its list.";
    Problem::forbidden(OUTSIDE_ITS_LIST, sentence)
}

#[cfg(test)]
mod tests {
    use axum::http::Method;
    use ever_pinler_core::access::AccessRule;
    use ever_pinler_plugin_api::tool::ToolNote;

    use super::*;
    use crate::policy::OperationPolicy;

    const READS: ToolName = ToolName::from_static("list_runs");
    const DECIDES: ToolName = ToolName::from_static("approve_pitch");

    fn step(tools: &[ToolName]) -> StepOfRun {
        StepOfRun {
            workspace: WorkspaceId(Uuid::from_u128(1)),
            project: Uuid::from_u128(2),
            assistant: None,
            run: AssistantRunId(Uuid::from_u128(3)),
            step: 1,
            works_for: RunFor::LocalOwner,
            tools: tools.iter().cloned().collect(),
        }
    }

    fn operation(tool: impl Into<ToolPolicy>) -> Operation {
        Operation {
            id: "listRuns".to_owned(),
            module: None,
            method: Method::GET,
            path: "/v1/projects/{id}/runs".to_owned(),
            policy: OperationPolicy::new(AccessRule::signed_in(), tool),
            query: BTreeSet::new(),
        }
    }

    #[test]
    fn every_line_of_the_list_is_a_name_and_stands_there_once() {
        let mut before = "";
        for name in unattended_tools() {
            assert!(ToolName::parse(name).is_ok(), "{name}");
            assert!(before < name, "{before} and {name} are not in order");
            before = name;
        }
        assert!(unattended_tools().count() > 20);
    }

    #[test]
    fn a_plan_that_names_a_tool_of_a_person_gets_a_pass_without_it() {
        let pass = RunPass::issue(step(&[READS, DECIDES]));
        assert!(pass.opens(&READS));
        assert!(!pass.opens(&DECIDES));
    }

    #[test]
    fn a_step_reaches_its_own_tools_in_its_own_project() {
        let pass = RunPass::issue(step(&[READS]));
        let own = format!("/v1/projects/{}/runs", pass.project());
        let reads = operation(ToolNote::new(READS));
        assert_eq!(pass.admits(&reads, &own), Ok(()));
        for address in ["/v1/projects/", "/v1/projects/p1/runs"] {
            let refused = pass.admits(&reads, address).expect_err(address);
            assert_eq!(refused.status, 404, "{address}");
        }
        let other = format!("/v1/projects/{}/runs", Uuid::from_u128(9));
        let refused = pass.admits(&reads, &other).expect_err("another project");
        assert_eq!((refused.status, refused.code.as_ref()), (404, "not_found"));
        for address in ["/v1/runs", "/v1/projects", "/v2/projects/x"] {
            let refused = pass.admits(&reads, address).expect_err(address);
            assert_eq!(refused.code, OUTSIDE_ITS_LIST, "{address}");
        }
    }

    #[test]
    fn a_tool_the_step_does_not_name_and_an_operation_without_a_tool_are_closed() {
        let pass = RunPass::issue(step(&[READS]));
        let own = format!("/v1/projects/{}/runs", pass.project());
        let another = ToolName::from_static("get_dashboard");
        assert!(is_unattended(&another), "other steps may have it");
        for closed in [
            operation(ToolNote::new(another)),
            operation(ToolNote::new(DECIDES)),
            operation(ToolPolicy::exempt("For people only.")),
        ] {
            let refused = pass.admits(&closed, &own).expect_err("closed");
            assert_eq!(refused, outside_its_list());
        }
    }
}
