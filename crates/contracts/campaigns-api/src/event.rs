// SPDX-License-Identifier: Apache-2.0
//! What others hear of a campaign: that it began, stands still, ended, or got more money. No name and no person.

use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::part::CampaignId;

/// The campaign an event is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AboutCampaign {
    /// The campaign.
    pub campaign_id: CampaignId,
    /// Its project.
    pub project_id: ProjectId,
}

/// The first day of an approved plan came.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CampaignStarted {
    /// The campaign.
    #[serde(flatten)]
    pub about: AboutCampaign,
    /// How many rows its plan has.
    pub rows: u32,
}

/// Somebody paused it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CampaignPaused {
    /// The campaign.
    #[serde(flatten)]
    pub about: AboutCampaign,
}

/// Somebody ended it before its plan was done. Nothing more goes out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CampaignStopped {
    /// The campaign.
    #[serde(flatten)]
    pub about: AboutCampaign,
    /// How many rows did not go out.
    pub not_done: u32,
}

/// How a campaign came to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum CampaignEnd {
    /// Its last day is over.
    LastDay,
    /// Nothing was left to do, and a person said so.
    NothingLeft,
}

/// It is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CampaignFinished {
    /// The campaign.
    #[serde(flatten)]
    pub about: AboutCampaign,
    /// How.
    pub how: CampaignEnd,
    /// How many rows did not go out.
    pub not_done: u32,
}

/// An owner gave it more money. What waited for it may go on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CampaignBudgetRaised {
    /// The campaign.
    #[serde(flatten)]
    pub about: AboutCampaign,
    /// How much it may spend now, in millionths of a US dollar. Nothing when there is no limit any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub micros: Option<u64>,
}

macro_rules! events {
    ($($event:ident, $name:literal, $about:literal;)*) => {
        $(impl Event for $event {
            const TYPE: EventType = EventType::from_static($name);
            const DESCRIPTION: &'static str = $about;
            const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

            fn record(&self) -> Option<Uuid> {
                Some(self.about.campaign_id.uuid())
            }
        })*

        #[cfg(test)]
        fn declared() -> Vec<ever_pinler_events_api::EventDecl> {
            vec![$(ever_pinler_events_api::EventDecl::of::<$event>()),*]
        }
    };
}

events! {
    CampaignStarted, "campaigns.campaign.started.v1", "The first day of an approved campaign came.";
    CampaignPaused, "campaigns.campaign.paused.v1", "Somebody paused a campaign.";
    CampaignStopped, "campaigns.campaign.stopped.v1", "Somebody ended a campaign before its plan was done.";
    CampaignFinished, "campaigns.campaign.finished.v1", "A campaign is over.";
    CampaignBudgetRaised, "campaigns.campaign.budget-raised.v1", "An owner gave a campaign more money.";
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::personal_data;
    use serde_json::json;

    use super::*;

    #[test]
    fn no_event_says_anything_about_a_person() {
        for event in declared() {
            assert_eq!(personal_data(&event), Vec::<String>::new());
        }
    }

    #[test]
    fn an_event_names_its_campaign_and_its_project() {
        let about = AboutCampaign {
            campaign_id: CampaignId(Uuid::from_u128(1)),
            project_id: ProjectId(Uuid::from_u128(2)),
        };
        let started = CampaignStarted { about, rows: 4 };
        assert_eq!(started.record(), Some(Uuid::from_u128(1)));
        let json = serde_json::to_value(&started).expect("JSON");
        let expected = json!({
            "campaignId": Uuid::from_u128(1),
            "projectId": Uuid::from_u128(2),
            "rows": 4,
        });
        assert_eq!(json, expected);
    }
}
