// SPDX-License-Identifier: Apache-2.0
//! Whether a module answers.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::problem::{MissingSetup, Problem};
use ever_pinler_core::scope::TenantScope;

use crate::answer::{ApiError, ApiResult};

/// Knows which modules are switched on.
#[async_trait]
pub trait ModuleSwitches: Send + Sync {
    /// Whether the module is on for the workspace of a request, or for the installation when the request has none.
    async fn is_on(&self, module: &ModuleId, scope: Option<&TenantScope>) -> ApiResult<bool>;
}

/// Every module is on.
#[derive(Debug, Clone, Copy, Default)]
pub struct AllOn;

#[async_trait]
impl ModuleSwitches for AllOn {
    async fn is_on(&self, _: &ModuleId, _: Option<&TenantScope>) -> ApiResult<bool> {
        Ok(true)
    }
}

/// Where a module is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwitchLevel {
    /// In the whole workspace, or by whoever runs the installation.
    Workspace,
    /// In one project. It stays on in the others.
    Project,
}

impl SwitchLevel {
    /// The word a program reads in the member `level`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Project => "project",
        }
    }
}

/// The answer of every operation of a module that is off for the workspace.
#[must_use]
pub fn module_off(module: &ModuleId) -> ApiError {
    let message = "This module is switched off here. An owner can switch it on in Settings.";
    off_at(SwitchLevel::Workspace, module, message.to_owned())
}

/// The same for a module that is off in the project of the request. `words` are its name with the verb that goes with it,
/// such as `Submissions are`.
#[must_use]
pub fn module_off_in_project(module: &ModuleId, words: &str) -> ApiError {
    let message = format!("{words} off in this project.");
    off_at(SwitchLevel::Project, module, message)
}

fn off_at(level: SwitchLevel, module: &ModuleId, message: String) -> ApiError {
    Problem::forbidden("module_off", message)
        .with("module", module.as_str())
        .with("level", level.as_str())
        .into()
}

/// The third state beside on and off: the part is on, and something it needs was never set up. A page shows the sentence
/// where the work would stand, and chat and programs read the same one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotReady {
    /// What a person reads: what cannot happen yet, what is missing and where to add it.
    pub sentence: String,
    /// The same for a program.
    pub setup: MissingSetup,
}

impl From<NotReady> for ApiError {
    fn from(state: NotReady) -> Self {
        Problem::not_set_up(state.sentence, &state.setup).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_module_that_is_off_says_where() {
        let module = ModuleId::from_static("submissions");
        let in_workspace = module_off(&module);
        let in_project = module_off_in_project(&module, "Submissions are");
        for (refused, level, sentence) in [
            (
                in_workspace,
                "workspace",
                "This module is switched off here. An owner can switch it on in Settings.",
            ),
            (
                in_project,
                "project",
                "Submissions are off in this project.",
            ),
        ] {
            let expected = Problem::forbidden("module_off", sentence)
                .with("module", "submissions")
                .with("level", level);
            assert_eq!(*refused.problem, expected);
        }
    }

    #[test]
    fn a_part_that_is_not_ready_refuses_with_its_own_sentence() {
        let state = NotReady {
            sentence: "E-mails cannot go out yet: no sender is ready.".to_owned(),
            setup: MissingSetup {
                missing: "sender".to_owned(),
                add_at: "/delivery/senders".to_owned(),
                works_without: "You can write and approve e-mails.".to_owned(),
            },
        };
        let expected = Problem::not_set_up(state.sentence.clone(), &state.setup);
        let refused = ApiError::from(state);
        assert_eq!(*refused.problem, expected);
        assert_eq!((refused.problem.status, refused.log), (409, None));
    }
}
