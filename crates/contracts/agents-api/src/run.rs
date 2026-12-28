// SPDX-License-Identifier: Apache-2.0
//! The states of a run and what they mean for others.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RunState {
    /// Its plan is being written.
    Planning,
    /// It waits. For what stands beside it, see [`WaitsFor`].
    Waits,
    /// It starts as soon as there is a place.
    Queued,
    /// It works.
    Working,
    /// A person paused it.
    Paused,
    /// It did what the plan says.
    Done,
    /// It did what the plan says, and there was nothing to report.
    NothingFound,
    /// A person stopped it.
    Stopped,
    /// It is at a limit and ended with what it has.
    Limit,
    /// It could not go on.
    Failed,
}

impl RunState {
    /// How it ended, or nothing while it is open.
    #[must_use]
    pub const fn ended(self) -> Option<Ended> {
        match self {
            Self::Done => Some(Ended::Done),
            Self::NothingFound => Some(Ended::NothingFound),
            Self::Stopped => Some(Ended::Stopped),
            Self::Limit => Some(Ended::Limit),
            Self::Failed => Some(Ended::Failed),
            Self::Planning | Self::Waits | Self::Queued | Self::Working | Self::Paused => None,
        }
    }
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Ended {
    /// It did what the plan says.
    Done,
    /// It did what the plan says, and there was nothing to report. That is a result.
    NothingFound,
    /// A person stopped it. What was made is kept.
    Stopped,
    /// It is at a limit in money, counts or time.
    Limit,
    /// It could not go on.
    Failed,
}

impl From<Ended> for RunState {
    fn from(ended: Ended) -> Self {
        match ended {
            Ended::Done => Self::Done,
            Ended::NothingFound => Self::NothingFound,
            Ended::Stopped => Self::Stopped,
            Ended::Limit => Self::Limit,
            Ended::Failed => Self::Failed,
        }
    }
}

/// What a run waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum WaitsFor {
    /// A person reads its plan, or a changed rest of it.
    Plan,
    /// A person does a step.
    Step,
    /// A person gives more money, or an owner raises a limit.
    Money,
    /// The next day, because the limit of this one is used.
    Day,
    /// A service that is down or asks to come back later.
    Service,
}

impl WaitsFor {
    /// Whether a person ends the waiting. The others end by themselves.
    #[must_use]
    pub const fn is_a_person(self) -> bool {
        matches!(self, Self::Plan | Self::Step | Self::Money)
    }
}

/// Whether a run found what it was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Found {
    /// Yes.
    Yes,
    /// No, there is nothing.
    No,
    /// It cannot say. This is an answer of its own and never a yes.
    NotSure,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_that_ended_says_how_in_the_same_word() {
        for ended in [
            Ended::Done,
            Ended::NothingFound,
            Ended::Stopped,
            Ended::Limit,
            Ended::Failed,
        ] {
            let state = RunState::from(ended);
            assert_eq!(state.ended(), Some(ended));
            let word = |value| serde_json::to_string(&value).expect("JSON");
            assert_eq!(
                word(serde_json::json!(ended)),
                word(serde_json::json!(state))
            );
        }
        for open in [
            RunState::Planning,
            RunState::Waits,
            RunState::Queued,
            RunState::Working,
            RunState::Paused,
        ] {
            assert_eq!(open.ended(), None, "{open:?}");
        }
    }

    #[test]
    fn a_day_and_a_service_need_nobody() {
        let needs_somebody = [
            (WaitsFor::Plan, true),
            (WaitsFor::Step, true),
            (WaitsFor::Money, true),
            (WaitsFor::Day, false),
            (WaitsFor::Service, false),
        ];
        for (waits_for, expected) in needs_somebody {
            assert_eq!(waits_for.is_a_person(), expected, "{waits_for:?}");
        }
    }
}
