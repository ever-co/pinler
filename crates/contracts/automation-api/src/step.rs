// SPDX-License-Identifier: Apache-2.0
//! One step for one person, and what came of it.

use ever_pinler_approvals_api::{Approval, Fingerprint};
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::ContactId;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::record::{Cause, RecordRef};
use ever_pinler_inbox_api::GroupId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::described::{Cost, LeavesPinler, Sends};
use crate::form::Settings;

/// The longest key of a step, in characters.
pub const KEY_LENGTH: usize = 200;

/// Whether a key has its length. Every method that takes one asks this first.
pub(crate) fn check_key(key: &str) -> Answer<()> {
    let length = key.chars().count();
    if (1..=KEY_LENGTH).contains(&length) {
        return Ok(());
    }
    let log = format!("a key has 1 to {KEY_LENGTH} characters, and this one {length}");
    Err(CallError::permanent("wrong_key", log))
}

/// A step that is to be done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RunStep {
    /// The same for this person and this step however often it is asked, 1 to [`KEY_LENGTH`] characters. The same key once
    /// more does nothing twice and gives the same answer.
    pub key: String,
    /// The project.
    pub project: ProjectId,
    /// The person. An automation that started without one has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// What it is done for: the stay of the person in the automation. A mail names it as its record, so the mails of one
    /// person can be stopped, and `delivery` can ask whether one is still wanted.
    pub what_for: RecordRef,
    /// The record of another module that the automation runs for, such as a row of a campaign. An automation that a person
    /// made has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<RecordRef>,
    /// In a series the [group of this mail](crate::SeriesMail::group), another one for each mail. The step hands it on to
    /// `delivery`. An automation that a person made has none: somebody can come in a second time there and gets the same words
    /// again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// What a person set.
    pub settings: Settings,
    /// What the start and the steps before gave, each under its place in the automation, such as `s2.found`.
    #[serde(default, skip_serializing_if = "Settings::is_empty")]
    pub given: Settings,
    /// The yes to this version of the automation, or to this one letter. A step that sends hands it on to the send.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<Approval>,
    /// What it sends, as whoever said yes read it. A step that sends takes the sender and the audience from here and reads no
    /// other. Left out by one that sends nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sends: Option<Sends>,
    /// What it costs at most, as whoever said yes read it. A step that was free then and costs something now needs a new yes. A
    /// higher price alone needs none, because the automation has its budget for the month.
    pub highest_cost: Cost,
    /// Who outside learns what about the person, as whoever said yes read it. The step tells nobody else, and nothing more.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaves: Vec<LeavesPinler>,
    /// What [`Prepare`](crate::ActionAsked::Prepare) made last. It goes out as it stands there, and the yes is for its mark.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prepared: Option<Prepared>,
    /// Who answers for it: whoever started the automation.
    pub actor: Actor,
    /// The automation, and how many of them stand in a row. It belongs to every change that comes of this step, else two
    /// automations start each other without an end. A step that runs [`Inside`](crate::Runs::Inside) has it on its
    /// transaction. One that runs [`Outside`](crate::Runs::Outside) hands it on with the key, and whoever writes what comes
    /// back says it with `caused_by`.
    pub cause: Cause,
}

/// A step to make ready before a person says yes to it, up to 3 days ahead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PrepareStep {
    /// The step as it will run. It has no approval yet. When it was made ready before, [`prepared`](RunStep::prepared) says
    /// what these words take the place of, and the module lets that go.
    pub step: RunStep,
    /// Which wording: 1 at first, and one more each time somebody wants other words. The same key with the same number makes
    /// nothing twice, costs nothing twice and gives the same answer. A new number gives a new mark, and a yes from before is
    /// for the old one, so a person reads the new words and says yes to them.
    pub wording: u32,
    /// The words a person wrote for this one mail, such as a version of a text in `templates`. Left out: the module takes the
    /// words of the settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<RecordRef>,
}

/// Something that was made ready and will not be sent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DropPrepared {
    /// The project.
    pub project: ProjectId,
    /// The key of its step.
    pub key: String,
    /// What was made ready.
    pub prepared: Prepared,
}

/// What is ready to be read before the yes, such as a letter to this one person. It holds no words of it, so nothing of an
/// erased person stays with the automation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Prepared {
    /// The record that holds it, which the page shows.
    pub record: RecordRef,
    /// The mark of what stands there. The yes is for this and nothing else.
    pub mark: Fingerprint,
    /// What it did cost to make it ready. It counts in the month from now on, also when nobody ever says yes.
    pub cost: Cost,
}

/// What came of a step. A step inside that answers with an error takes the whole transaction back, so an answer that was lost
/// outside is no error there: it is [`NotKnown`](Self::NotKnown).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum StepResult {
    /// It is done.
    Done {
        /// The record it made. A step that sends names the mail itself: `delivery:message:<id>`, the same as
        /// [`Start::record`](crate::Start::record) of what comes of that mail, such as a link that somebody follows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        record: Option<RecordRef>,
        /// What it gives to the steps behind it, by the names in [`gives`](crate::ActionDecl::gives).
        #[serde(default, skip_serializing_if = "Settings::is_empty")]
        values: Settings,
        /// What it did cost, without what it cost to make it [ready](Prepared::cost). That is counted already.
        cost: Cost,
        /// When it was done. The next wait counts from here, and for a mail that is when it left.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
    /// It goes on without the engine, such as a mail that waits for its turn. The engine asks once more with the same key when
    /// one of the events in [`ended_by`](crate::ActionDecl::ended_by) names this record, or at this time.
    Waits {
        /// The record that is under way.
        on: RecordRef,
        /// When to ask at the latest.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        until: OffsetDateTime,
    },
    /// It is not for this person, and the person goes on, such as a mail to an address that takes none.
    LeftOut {
        /// A stable word for programs, such as `bounced`.
        code: String,
        /// What a person reads.
        why: String,
    },
    /// Nobody knows whether it was done, such as a mail whose answer from the service was lost. The person goes on, and
    /// nothing does it again by itself. For the pause between two mails it counts as done at this time, and for the money
    /// of the month as the [most it can cost](crate::ActionDescribed::highest_cost). Only a person who looked can say more.
    NotKnown {
        /// The record that may have been made. A step that sends names the mail, as in [`Done`](Self::Done).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        record: Option<RecordRef>,
        /// When it was tried. The next wait counts from here.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        at: OffsetDateTime,
    },
    /// It was refused, and nothing happened. Whoever is not certain of that says so with [`NotKnown`](Self::NotKnown), or with
    /// an error when the step may be asked [again](crate::ActionDecl::resend).
    Failed(Problem),
}

impl StepResult {
    /// When a mail of this step counts as gone, for the pause before the next one to the same person: when it left, or when
    /// it was tried and nobody knows. Nothing for what certainly did not go, and for what still waits.
    #[must_use]
    pub const fn counts_from(&self) -> Option<OffsetDateTime> {
        match self {
            Self::Done { at, .. } | Self::NotKnown { at, .. } => Some(*at),
            Self::Waits { .. } | Self::LeftOut { .. } | Self::Failed(_) => None,
        }
    }
}
