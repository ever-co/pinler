// SPDX-License-Identifier: Apache-2.0
//! What others hear of a signal. No title, no address and nobody's name: who wants to read it asks for it.

use ever_pinler_core::name::{EventType, RecordKind};
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::{Audience, Event};
use ever_pinler_people_api::CompanyId;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_receivers_api::OutsideEventDecl;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;
use time::macros::date;
use uuid::Uuid;

use crate::day;
use crate::kind::SignalKind;
use crate::signal::{OutWhy, SignalId};
use crate::watch::WatchId;

/// Something was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeFound {
    /// The signal.
    pub signal_id: SignalId,
    /// Its project.
    pub project_id: ProjectId,
    /// The watch that found it.
    pub watch_id: WatchId,
    /// The record of another module the watch is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub what_for: Option<RecordRef>,
    /// What it is.
    pub kind: SignalKind,
    /// The company it is about, when the project knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub company_id: Option<CompanyId>,
    /// The day it happened, or was seen.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub happened_on: Date,
}

/// A signal turned out to be wrong or of no use. Whoever counted it or started something with it takes that back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangeWithdrawn {
    /// What was found.
    #[serde(flatten)]
    pub found: ChangeFound,
    /// Why it goes.
    pub why: OutWhy,
}

const AUDIENCES: &[Audience] = &[Audience::Parts, Audience::WebApp, Audience::Webhooks];

impl Event for ChangeFound {
    const TYPE: EventType = EventType::from_static("signals.change.found.v1");
    const DESCRIPTION: &'static str =
        "Something happened at a company, on a page or to a number that a project watches.";
    const AUDIENCES: &'static [Audience] = AUDIENCES;

    fn record(&self) -> Option<Uuid> {
        Some(self.signal_id.uuid())
    }
}

impl Event for ChangeWithdrawn {
    const TYPE: EventType = EventType::from_static("signals.change.withdrawn.v1");
    const DESCRIPTION: &'static str =
        "A person said that something Pinler found is wrong or of no use.";
    const AUDIENCES: &'static [Audience] = AUDIENCES;

    fn record(&self) -> Option<Uuid> {
        Some(self.found.signal_id.uuid())
    }
}

/// Where a signal can be read.
const SIGNAL: &str = "/v1/projects/{project}/signals/{record}";

/// How these events read at a receiver of the workspace.
#[must_use]
pub fn outside_events() -> Vec<OutsideEventDecl> {
    let found = ChangeFound {
        signal_id: SignalId(made_up(0x18)),
        project_id: ProjectId(made_up(0x02)),
        watch_id: WatchId(made_up(0x19)),
        what_for: None,
        kind: SignalKind::JOB_ADS,
        company_id: Some(CompanyId(made_up(0x20))),
        happened_on: date!(2027 - 03 - 04),
    };
    let withdrawn = ChangeWithdrawn {
        found: found.clone(),
        why: OutWhy::AnotherCompany,
    };
    let signal = || RecordKind::from_static("signal");
    let new = "Something new was found about a company or a topic you watch.";
    let wrong = "Something that was found turned out to be wrong.";
    vec![
        OutsideEventDecl::of(&found, signal(), new).read_at(SIGNAL),
        OutsideEventDecl::of(&withdrawn, signal(), wrong).read_at(SIGNAL),
    ]
}

/// The id of a made-up record.
const fn made_up(number: u128) -> Uuid {
    Uuid::from_u128(0x0193_a000_0000_7000_8000_0000_0000_0000 + number)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::declaration::Declaration as _;
    use ever_pinler_events_api::{EventDecl, personal_data};
    use ever_pinler_receivers_api::outside_problems;
    use ever_pinler_receivers_api::testing::differences_from_table;
    use serde_json::json;

    use super::*;

    #[test]
    fn no_event_holds_a_text_or_a_person() {
        for event in [
            EventDecl::of::<ChangeFound>(),
            EventDecl::of::<ChangeWithdrawn>(),
        ] {
            assert_eq!(personal_data(&event), [] as [String; 0]);
        }
    }

    #[test]
    fn both_events_read_outside_as_the_table_says() {
        let declared = [
            EventDecl::of::<ChangeFound>(),
            EventDecl::of::<ChangeWithdrawn>(),
        ];
        let said = outside_events();
        assert_eq!(outside_problems(&declared, &said), [] as [String; 0]);
        assert_eq!(differences_from_table(&said), [] as [String; 0]);
        for one in said {
            assert_eq!(one.problems(), [] as [String; 0], "{}", one.outside);
        }
    }

    #[test]
    fn an_event_is_written_like_this() {
        let id = Uuid::from_u128;
        let found = ChangeFound {
            signal_id: SignalId(id(1)),
            project_id: ProjectId(id(2)),
            watch_id: WatchId(id(3)),
            what_for: None,
            kind: SignalKind::JOB_ADS,
            company_id: Some(CompanyId(id(4))),
            happened_on: date!(2026 - 03 - 02),
        };
        let withdrawn = ChangeWithdrawn {
            found,
            why: OutWhy::AnotherCompany,
        };
        let expected = json!({
            "signalId": id(1),
            "projectId": id(2),
            "watchId": id(3),
            "kind": "job-ads",
            "companyId": id(4),
            "happenedOn": "2026-03-02",
            "why": "another-company",
        });
        assert_eq!(serde_json::to_value(&withdrawn).expect("JSON"), expected);
        assert_eq!(withdrawn.record(), Some(id(1)));
        assert_eq!(withdrawn.found.record(), Some(id(1)));
    }
}
