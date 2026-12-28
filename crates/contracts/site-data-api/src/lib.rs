// SPDX-License-Identifier: Apache-2.0
//! What others ask and learn of the customer's own site data: the service of the module `site-data`, in [`figures`],
//! and its events: a page that left the index, and clicks that fell.

pub mod figures;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::name::EventType;
use ever_pinler_events_api::{Audience, Event};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// A page that was in the index at its check before is not in it now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PageLeftIndex {
    /// The index state of the page.
    pub state: Uuid,
    /// The connection that checked it.
    pub connection: Uuid,
    /// The project of the site.
    pub project: Uuid,
    /// The verdict of the source, in its words, such as `NEUTRAL`.
    #[schemars(extend("x-public" = "one of the few verdicts a search engine gives every site"))]
    pub verdict: Option<String>,
    /// What the source says about the page's coverage, in its words.
    #[schemars(extend("x-public" = "one of the coverage states a search engine names for every site"))]
    pub coverage: Option<String>,
}

impl Event for PageLeftIndex {
    const TYPE: EventType = EventType::from_static("site-data.page.left-index.v1");
    const DESCRIPTION: &'static str =
        "A page that was in the index of a search engine at its check before is not in it now.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.state)
    }
}

/// The clicks of a connection's last 7 settled days fell against the 7 days before by more than its workspace allows.
/// Told after the daily import of search data, so once a day while the fall lasts; the days say which week it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClicksFell {
    /// The connection whose clicks fell.
    pub connection: Uuid,
    /// The project of the site.
    pub project: Uuid,
    /// The first of the 7 days, such as `2026-02-23`.
    #[schemars(extend("format" = "date"))]
    pub from: String,
    /// The last of the 7 days, the newest the source settled.
    #[schemars(extend("format" = "date"))]
    pub to: String,
    /// The clicks of web search in the 7 days, the queries the source hides included.
    pub clicks: i64,
    /// The same in the 7 days before.
    pub clicks_before: i64,
    /// How much they fell, in whole percent rounded down.
    pub fell_percent: u32,
    /// The fall the workspace tells about, in percent: it fell by more.
    pub threshold_percent: u32,
}

impl Event for ClicksFell {
    const TYPE: EventType = EventType::from_static("site-data.clicks.fell.v1");
    const DESCRIPTION: &'static str = "The clicks of a connection's last 7 settled days fell against the 7 days before by more than the workspace setting.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::WebApp];

    fn record(&self) -> Option<Uuid> {
        Some(self.connection)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_events_api::{EventDecl, personal_data};
    use serde_json::json;

    use super::*;

    #[test]
    fn the_event_holds_ids_and_the_words_of_the_source() {
        let event = PageLeftIndex {
            state: Uuid::nil(),
            connection: Uuid::nil(),
            project: Uuid::nil(),
            verdict: Some("NEUTRAL".to_owned()),
            coverage: Some("Crawled - currently not indexed".to_owned()),
        };
        let written = serde_json::to_value(&event).unwrap_or_default();
        assert_eq!(written["verdict"], json!("NEUTRAL"));
        assert_eq!(event.record(), Some(Uuid::nil()));
        assert_eq!(
            personal_data(&EventDecl::of::<PageLeftIndex>()),
            Vec::<String>::new()
        );
    }

    #[test]
    fn clicks_that_fell_hold_ids_days_and_numbers() {
        let event = ClicksFell {
            connection: Uuid::nil(),
            project: Uuid::nil(),
            from: "2026-02-23".to_owned(),
            to: "2026-03-01".to_owned(),
            clicks: 60,
            clicks_before: 100,
            fell_percent: 40,
            threshold_percent: 30,
        };
        let written = serde_json::to_value(&event).unwrap_or_default();
        assert_eq!(
            (&written["clicksBefore"], &written["fellPercent"]),
            (&json!(100), &json!(40))
        );
        assert_eq!(event.record(), Some(Uuid::nil()));
        assert_eq!(
            personal_data(&EventDecl::of::<ClicksFell>()),
            Vec::<String>::new()
        );
    }
}
