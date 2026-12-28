// SPDX-License-Identifier: Apache-2.0
//! What the module `automation` tells the others. Every event holds ids, numbers and codes, and nothing about a person.

use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::EventType;
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::enrol::{AutomationId, EnrolmentId};
use crate::series::StepId;

/// Somebody came into an automation. Whoever waits in line has not come in yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EnrolmentStarted {
    /// The stay.
    pub enrolment_id: EnrolmentId,
    /// The automation.
    pub automation_id: AutomationId,
    /// The version they came into.
    pub version: u32,
    /// The project.
    pub project_id: ProjectId,
    /// The person.
    pub contact_id: ContactId,
}

/// Somebody left an automation before its end, or left the line in front of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EnrolmentLeft {
    /// The stay.
    pub enrolment_id: EnrolmentId,
    /// The automation.
    pub automation_id: AutomationId,
    /// The version they were in.
    pub version: u32,
    /// The project.
    pub project_id: ProjectId,
    /// The person.
    pub contact_id: ContactId,
    /// Why: the [code](crate::LeaveReason::code) of the reason somebody was taken out for, or a word of the module itself, such
    /// as [`MERGED`](crate::MERGED).
    #[schemars(extend("x-public" = "the codes are in the documentation"))]
    pub code: String,
}

/// Somebody reached the end of an automation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EnrolmentFinished {
    /// The stay.
    pub enrolment_id: EnrolmentId,
    /// The automation.
    pub automation_id: AutomationId,
    /// The version they were in.
    pub version: u32,
    /// The project.
    pub project_id: ProjectId,
    /// The person.
    pub contact_id: ContactId,
}

/// A person said yes to a version of an automation, and it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowPublished {
    /// The automation.
    pub automation_id: AutomationId,
    /// The version.
    pub version: u32,
    /// The project.
    pub project_id: ProjectId,
}

/// An automation stopped to go on by itself. Whoever is inside waits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AutomationPaused {
    /// The automation.
    pub automation_id: AutomationId,
    /// The project.
    pub project_id: ProjectId,
    /// Why, such as `by-hand` or `approval-outdated`.
    #[schemars(extend("x-public" = "the codes are in the documentation"))]
    pub code: String,
}

/// A mail of a series comes near and waits for a yes of its owner. It is told
/// [`ASKED_DAYS_AHEAD`](crate::ASKED_DAYS_AHEAD) days before the mail is due for the first of them, and once more each time the
/// [mark](crate::MailAsItIs::mark) of the waiting mail is another one than the owner was told of last. When it had its yes and
/// lost it, it is told anew as well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeriesWaits {
    /// The automation.
    pub automation_id: AutomationId,
    /// The project.
    pub project_id: ProjectId,
    /// The record the series belongs to.
    pub record: RecordRef,
    /// The mail.
    pub step: StepId,
    /// How many people wait for it now.
    pub people: u32,
    /// How many can still come to it, because they are at a mail before. The yes is for them too.
    pub to_come: u32,
    /// When it is due for the first of them.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub due_at: OffsetDateTime,
}

impl Event for EnrolmentStarted {
    const TYPE: EventType = EventType::from_static("automation.enrolment.started.v1");
    const DESCRIPTION: &'static str = "Somebody came into an automation.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.enrolment_id.uuid())
    }
}

impl Event for EnrolmentLeft {
    const TYPE: EventType = EventType::from_static("automation.enrolment.left.v1");
    const DESCRIPTION: &'static str = "Somebody left an automation before its end.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.enrolment_id.uuid())
    }
}

impl Event for EnrolmentFinished {
    const TYPE: EventType = EventType::from_static("automation.enrolment.finished.v1");
    const DESCRIPTION: &'static str = "Somebody reached the end of an automation.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::Webhooks];

    fn record(&self) -> Option<Uuid> {
        Some(self.enrolment_id.uuid())
    }
}

impl Event for WorkflowPublished {
    const TYPE: EventType = EventType::from_static("automation.workflow.published.v1");
    const DESCRIPTION: &'static str = "A version of an automation was approved and runs.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.automation_id.uuid())
    }
}

impl Event for AutomationPaused {
    const TYPE: EventType = EventType::from_static("automation.automation.paused.v1");
    const DESCRIPTION: &'static str =
        "An automation was paused, by a person or because something is missing.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.automation_id.uuid())
    }
}

impl Event for SeriesWaits {
    const TYPE: EventType = EventType::from_static("automation.series.waits.v1");
    const DESCRIPTION: &'static str = "A mail of a series waits for a yes of its owner.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.automation_id.uuid())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    #[test]
    fn no_event_holds_anything_about_a_person() {
        let declared = [
            EventDecl::of::<EnrolmentStarted>(),
            EventDecl::of::<EnrolmentLeft>(),
            EventDecl::of::<EnrolmentFinished>(),
            EventDecl::of::<WorkflowPublished>(),
            EventDecl::of::<AutomationPaused>(),
            EventDecl::of::<SeriesWaits>(),
        ];
        for one in declared {
            assert_eq!(personal_data(&one), [] as [String; 0]);
        }
    }

    #[test]
    fn an_event_names_the_stay_as_its_record() {
        let [stay, other] = [7, 8].map(Uuid::from_u128);
        let left = EnrolmentLeft {
            enrolment_id: EnrolmentId(stay),
            automation_id: AutomationId(other),
            version: 2,
            project_id: ProjectId(other),
            contact_id: ContactId(other),
            code: "answered".to_owned(),
        };
        assert_eq!(left.record(), Some(stay));
        let expected = json!({
            "enrolmentId": stay,
            "automationId": other,
            "version": 2,
            "projectId": other,
            "contactId": other,
            "code": "answered",
        });
        assert_eq!(serde_json::to_value(&left).expect("JSON"), expected);
    }
}
