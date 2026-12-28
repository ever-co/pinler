// SPDX-License-Identifier: Apache-2.0
//! What others learn from the module `audits`: a crawl ended, with its health and the count of its issues, and, through
//! `audits.history@1`, which audits of a project completed and which of them can be compared. With the feature `testing`
//! there is a fake in memory and the suite that the fake and the module both pass.

mod history;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use history::{AuditHistory, AuditsAsked, CompletedAudit, MOST_AUDITS, ProjectId};

/// How a crawl ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CrawlEnd {
    /// It read every page it could.
    Done,
    /// A person stopped it. Its issues are those of the pages it read.
    Stopped,
    /// It could not go on.
    Failed,
}

/// A crawl of a site ended, and its issues are found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CrawlEnded {
    /// The crawl.
    pub crawl: Uuid,
    /// The project of the site, when it has one.
    pub project: Option<Uuid>,
    /// How it ended.
    pub end: CrawlEnd,
    /// The addresses it read.
    pub pages: u32,
    /// The health of the site from 0 to 100, when it read a page of HTML.
    pub health: Option<u8>,
    /// Issues of severity error.
    pub errors: u32,
    /// Issues of severity warning.
    pub warnings: u32,
    /// Issues of severity notice.
    pub notices: u32,
    /// Issues the crawl before did not find.
    pub new: u32,
    /// Issues the crawl before found, and this one no longer does.
    pub fixed: u32,
}

impl Event for CrawlEnded {
    const TYPE: EventType = EventType::from_static("audits.crawl.ended.v1");
    const DESCRIPTION: &'static str =
        "A crawl of a site ended: its health and the number of its issues are known.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.crawl)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_event_holds_nothing_about_a_person() {
        let event = EventDecl::of::<CrawlEnded>();
        assert_eq!(personal_data(&event), Vec::<String>::new());
    }

    #[test]
    fn the_event_keeps_its_form() {
        let ended = CrawlEnded {
            crawl: Uuid::nil(),
            project: None,
            end: CrawlEnd::Stopped,
            pages: 120,
            health: Some(87),
            errors: 3,
            warnings: 10,
            notices: 4,
            new: 2,
            fixed: 5,
        };
        let written = serde_json::to_value(&ended).expect("an event");
        let expected = json!({
            "crawl": "00000000-0000-0000-0000-000000000000",
            "project": null,
            "end": "stopped",
            "pages": 120,
            "health": 87,
            "errors": 3,
            "warnings": 10,
            "notices": 4,
            "new": 2,
            "fixed": 5,
        });
        assert_eq!(written, expected);
        assert_eq!(ended.record(), Some(Uuid::nil()));
    }
}
