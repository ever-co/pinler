// SPDX-License-Identifier: Apache-2.0
//! What a step does with its settings, as a person reads it before the yes.

use ever_pinler_approvals_api::{Covers, Fingerprint, PurposeKind, approval_outdated};
use ever_pinler_core::name::DeclName;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_inbox_api::SenderId;
use ever_pinler_subscribers_api::AudienceId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::form::Settings;
use crate::step::RunStep;

/// What a step does with its settings. A person reads all of it before the automation starts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ActionDescribed {
    /// The sentence of the row, such as "Send the e-mail Three things to try first". It is there for wrong settings too.
    pub sentence: String,
    /// What is wrong with the settings, each at the name of its field. The form was checked before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<FieldProblem>,
    /// Whether each one waits for a yes of its own. A letter always does.
    #[serde(default)]
    pub asks_each: bool,
    /// What it sends. Left out by a step that sends nothing, and while [`problems`](Self::problems) say what is missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sends: Option<Sends>,
    /// What it sets off with these settings, so that nobody builds a ring.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sets_off: Vec<SetOff>,
    /// What one step costs at most, with what [`Prepare`](ActionAsked::Prepare) costs in it.
    pub highest_cost: Cost,
    /// Who outside learns what about the person. A step that is declared to do [nothing outside](Effect::NothingOutside) has
    /// none. The mark of the plan in the yes holds this too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaves: Vec<LeavesPinler>,
}

impl ActionDescribed {
    /// Whether an automation with this step starts only after a person read it and said yes: it sends, it costs money, or
    /// somebody outside learns something about a person. This is the one place that says so.
    #[must_use]
    pub const fn needs_yes(&self) -> bool {
        let lets_out = !self.leaves.is_empty();
        self.sends.is_some() || self.asks_each || lets_out || !self.highest_cost.is_nothing()
    }

    /// Whether a step is still what a person said yes to, or [`approval_outdated`]. The settings can be the same while a
    /// module changed the text, the sender or the audience behind them, or while something free got a price. So the engine asks
    /// [`Describe`](ActionAsked::Describe) once more right before each run, and compares the answer with the step here. What
    /// is wrong with the settings by now stands in [`problems`](Self::problems).
    pub fn is_still(&self, step: &RunStep) -> Result<(), Problem> {
        let is_the_same = self.sends == step.sends && self.leaves == step.leaves;
        let was_free = step.highest_cost.is_nothing();
        let costs_now = was_free && !self.highest_cost.is_nothing();
        let has_its_yes = step.approval.is_some() || !self.needs_yes();
        if is_the_same && has_its_yes && !costs_now {
            return Ok(());
        }
        Err(approval_outdated())
    }
}

/// What a step sends, for the yes that covers it. The mark of the plan in that yes, [`Covers::plan`], is made over the steps
/// with all of this in it, so none of it can be exchanged later: [`ActionDescribed::is_still`] compares it before each run.
///
/// [`Covers::plan`]: ever_pinler_approvals_api::Covers::plan
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Sends {
    /// Why it may be sent: marketing, or a letter to somebody new. [`ActionDecl::check`] says why it is nothing else.
    pub purpose: PurposeKind,
    /// The mark of each text before names are filled in, one at least. When one is different later, the yes no longer covers
    /// the step.
    pub texts: Vec<Fingerprint>,
    /// Who it comes from.
    pub sender: StepSender,
    /// The audience it goes to. Marketing names one and nothing else does. Before a step the engine asks `delivery` whether
    /// the person may get it, and that depends on the audience.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audience: Option<AudienceId>,
}

/// The sender of a step. A module could name one sender and the mark of another, and nothing here can tell. So the engine
/// reads the sender by its id from `delivery.senders@1` before it asks for the yes and again before each run, and stops when
/// the mark there is not this one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct StepSender {
    /// The sender. The engine asks `delivery` whether it has room and which countries it writes to.
    pub id: SenderId,
    /// Its mark, as `delivery` says it. When it is different later, the yes no longer covers the step.
    pub mark: Fingerprint,
}

/// A start that a step can set off.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SetOff {
    /// The start.
    pub start: DeclName,
    /// What it will say, as far as the settings tell. [`can_fit`](crate::can_fit) compares it with the settings of another
    /// automation.
    #[serde(default, skip_serializing_if = "Settings::is_empty")]
    pub values: Settings,
}

/// What a step costs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Cost {
    /// Nothing.
    Free,
    /// So many millionths of a US dollar.
    MicroUsd(u64),
    /// Nobody can say.
    NotMeasured,
}

impl Cost {
    /// Whether it is nothing.
    #[must_use]
    pub const fn is_nothing(self) -> bool {
        matches!(self, Self::Free | Self::MicroUsd(0))
    }
}

/// What somebody outside learns about a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeavesPinler {
    /// Who, such as `api.example.com`.
    pub to: String,
    /// What, by the names of declared facts, such as `people.company`.
    pub facts: Vec<DeclName>,
}

impl Sends {
    /// Whether a yes names each of these texts, and this sender. The audience stands in the mark of its plan alone.
    #[must_use]
    pub fn is_in(&self, covers: &Covers) -> bool {
        let names_the_sender = covers.sender.as_ref() == Some(&self.sender.mark);
        names_the_sender && self.texts.iter().all(|text| covers.texts.contains(text))
    }

    /// What contradicts itself in what a step says it sends.
    pub(crate) fn mistake(&self, described: &ActionDescribed) -> Option<&'static str> {
        if self.purpose == PurposeKind::Service {
            return Some(
                "a service mail needs a reason from the list of delivery, and none of them is an automation",
            );
        }
        if self.purpose == PurposeKind::Reply {
            return Some("an answer names the message it answers, and no step is told of one");
        }
        if (self.purpose == PurposeKind::Marketing) != self.audience.is_some() {
            return Some("marketing names its audience, and nothing else has one");
        }
        if self.purpose.is_a_letter() && !described.asks_each {
            return Some("it sends letters, and each letter needs a yes of its own");
        }
        if self.texts.is_empty() && described.problems.is_empty() {
            return Some("it sends, and names no text");
        }
        None
    }
}
