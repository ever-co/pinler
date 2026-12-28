// SPDX-License-Identifier: Apache-2.0
//! Whether a step runs at once or waits for the person, and why. A text from outside can steer a model, so what it may
//! do then does not depend on the model: once such a text stands in the conversation every change waits, and an address
//! the model put together is never opened without the person seeing it whole.

use ever_pinler_module_api::OfferedTool;

use super::Turn;
use super::addresses::Addresses;
use super::part::{Part, Step, StepState};
use crate::tables::message;
use crate::views::ChatContext;

/// Why a step waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Why {
    /// It stands for the word of a person.
    PersonsWord,
    /// It changes something, and a text from outside stands in the conversation.
    OutsideText,
    /// It opens these addresses, which nobody wrote and no answer named.
    UnknownAddress(Vec<String>),
    /// It may cost money, reach beyond Pinler or destroy something.
    MayCost,
}

impl Turn {
    /// Why this step waits for the person, or nothing when it runs at once.
    pub(super) fn why_it_waits(&self, step: &Step, tool: &OfferedTool) -> Option<Why> {
        if tool.decision.is_some() {
            return Some(Why::PersonsWord);
        }
        if tool.may_change() && self.holds_outside_text() {
            return Some(Why::OutsideText);
        }
        if tool.may_reach_out() {
            let unknown = Addresses::of(&self.earlier, &self.parts()).unknown_in(&step.input);
            if !unknown.is_empty() {
                return Some(Why::UnknownAddress(unknown));
            }
        }
        tool.asks_first().then_some(Why::MayCost)
    }

    /// Whether a text somebody outside wrote stands in the conversation: in an answer of a tool, or in what a page
    /// handed over with a question. It stays there, so this holds for the rest of the conversation.
    fn holds_outside_text(&self) -> bool {
        let handed_over = self.earlier.iter().any(hands_over_a_text);
        handed_over
            || self.earlier.iter().any(|row| {
                let parts = serde_json::from_value::<Vec<Part>>(row.parts.clone());
                // What cannot be read may hold anything, so it counts.
                parts.map_or(true, |parts| self.has_read_outside(&parts))
            })
            || self.has_read_outside(&self.parts())
    }

    fn has_read_outside(&self, parts: &[Part]) -> bool {
        parts.iter().any(|part| match part {
            Part::Step(step) => has_answered(step) && self.may_hold_outside_text(&step.tool),
            Part::Text { .. } => false,
        })
    }

    /// A tool that is not offered any more says nothing about its answers, so they count.
    fn may_hold_outside_text(&self, tool: &str) -> bool {
        let tool = self.offered.iter().find(|offered| offered.name == tool);
        tool.is_none_or(|tool| tool.outside_text)
    }
}

/// Whether an answer of a tool of this installation stands in the step. A failure counts: it may repeat what was read.
fn has_answered(step: &Step) -> bool {
    step.module.is_some() && matches!(step.state, StepState::Done | StepState::Failed)
}

/// Whether a page handed over a passage of what the person looked at.
fn hands_over_a_text(row: &message::Model) -> bool {
    let context = row.context.clone();
    let context: Option<ChatContext> = context.and_then(|value| serde_json::from_value(value).ok());
    context.is_some_and(|context| context.about.is_some_and(|about| !about.trim().is_empty()))
}
