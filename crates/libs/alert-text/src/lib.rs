// SPDX-License-Identifier: Apache-2.0
//! The words of an alert as people read them outside of Pinler, the same in every channel.
//!
//! [`AlertText::of`] turns the event of an alert into what a message holds: what happened, when it was seen, and where
//! it leads. A channel writes these in its own form, such as a mail or the markup of a chat. The links start at the
//! origin of the web workspace ([`origin::web`]); without one the message names the project and the run. [`chat`] holds
//! what the channels of chat services share: how long they wait for a busy one, and what a failure says.

pub mod chat;
pub mod origin;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_alert_sink_api::AlertEvent;
use time::UtcOffset;

/// The headline of a kind the channels do not know, such as one added after them: the alert still reaches the people.
const OTHER: &str = "A new alert is in the project inbox";

/// A place in the web workspace a message leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// What a person reads.
    pub label: &'static str,
    /// The address.
    pub url: String,
}

/// Where an alert leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lead {
    /// The places in the web workspace, the first one where a person acts.
    Links(Vec<Link>),
    /// The project and the run in words, for an installation whose web address nobody set.
    Named(String),
}

/// What a message about an alert holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertText {
    /// What happened, without a full stop.
    pub headline: String,
    /// When it was seen, as a sentence, in UTC to the minute.
    pub observed: String,
    /// What the alert says beside that, a sentence a line.
    pub details: Vec<String>,
    /// Where it leads.
    pub lead: Lead,
}

impl AlertText {
    /// The words of this event, with links from this origin of the web workspace.
    #[must_use]
    pub fn of(event: &AlertEvent, origin: Option<&str>) -> Self {
        let lead = match origin {
            Some(origin) => Lead::Links(links(event, origin)),
            None => Lead::Named(named(event)),
        };
        Self {
            headline: headline(event),
            observed: format!("Observed {}.", observed(event)),
            details: event.details.clone(),
            lead,
        }
    }

    /// The lines after the time: one for each link, written by the channel, or the sentence that names the project.
    #[must_use]
    pub fn leads(&self, link: impl Fn(&Link) -> String) -> Vec<String> {
        match &self.lead {
            Lead::Links(links) => links.iter().map(link).collect(),
            Lead::Named(sentence) => vec![sentence.clone()],
        }
    }
}

fn headline(event: &AlertEvent) -> String {
    let fixed = match event.trigger.as_str() {
        "run-failed" => "A research check failed",
        "listing-removed" => "A destination no longer lists your product",
        "outreach-needs-you" => "A reply needs you",
        "pitch-drafted" => "A draft is ready to read",
        "mention-live" => "A page now mentions your product",
        "mention-removed" => "A page no longer mentions your product",
        "submissions-weekly" => "Submissions changed this week",
        "destinations-found" => "New sites and lists to submit to",
        "link-back-missing" => "Your page no longer links back to a destination",
        "visibility-late" => "An answer engine of your project stopped answering",
        "visibility-ceiling" => "The checks of your project paused at the monthly ceiling",
        "visibility-answers-leaving" => "The oldest answers of your project leave in two weeks",
        "visibility-drop" => "Answers name your brand less than the week before",
        "visibility-content-gap" => "More prompts of your project lead to competitors only",
        "visibility-weekly" => "Your week in the answers of the engines",
        "visibility-new-competitor" => "Answers name companies you do not track",
        "clicks-fell" => "Clicks from search fell",
        "page-left-index" => "A page left the search index",
        "rank-changed" => return moved(event),
        _ => OTHER,
    };
    fixed.to_owned()
}

fn moved(event: &AlertEvent) -> String {
    let (Some(before), Some(now)) = (event.previous_position, event.current_position) else {
        return OTHER.to_owned();
    };
    let direction = if now < before { "up" } else { "down" };
    format!("Organic rank moved {direction} from {before} to {now}")
}

/// The page where a person acts on an alert Pinler raised itself, as the inbox links it.
fn page(trigger: &str) -> Option<(&'static str, &'static str)> {
    match trigger {
        "listing-removed" | "submissions-weekly" | "destinations-found" | "link-back-missing" => {
            Some(("Open Submissions", "/submissions"))
        }
        "outreach-needs-you" | "pitch-drafted" | "mention-live" | "mention-removed" => {
            Some(("Open Mentions", "/mentions"))
        }
        "visibility-late" => Some(("Open Engines", "/visibility/engines")),
        "visibility-ceiling" => Some(("Open Cost", "/visibility/cost")),
        "visibility-answers-leaving" => Some(("Open Visibility settings", "/visibility/settings")),
        // It compares two weeks; the usual month of the page would not show the fall.
        "visibility-drop" => Some(("Open Visibility", "/visibility?days=7")),
        "visibility-content-gap" => Some(("Open Sources", "/visibility/sources")),
        "visibility-weekly" => Some(("Open Visibility", "/visibility")),
        "visibility-new-competitor" => Some(("Open Brand", "/visibility/brand")),
        "clicks-fell" => Some(("Open Search performance", "/site-data")),
        "page-left-index" => Some(("Open Indexing", "/site-data/indexing")),
        _ => None,
    }
}

fn links(event: &AlertEvent, origin: &str) -> Vec<Link> {
    let project = format!("{origin}/projects/{}", event.project_id);
    let run = |label, id| Link {
        label,
        url: format!("{project}/runs/{id}"),
    };
    let page = page(event.trigger.as_str()).map(|(label, path)| Link {
        label,
        url: format!("{project}{path}"),
    });
    let own = event.run_id.map(|id| run("Open the run", id));
    let earlier = event.baseline_run_id.map(|id| run("Previous run", id));
    [page, own, earlier].into_iter().flatten().collect()
}

fn named(event: &AlertEvent) -> String {
    let project = event.project_id;
    match event.run_id {
        Some(run) => format!("Project {project}, run {run}."),
        None => format!("Project {project}."),
    }
}

fn observed(event: &AlertEvent) -> String {
    let at = event.observed_at.to_offset(UtcOffset::UTC);
    let (year, month, day) = (at.year(), u8::from(at.month()), at.day());
    let (hour, minute) = (at.hour(), at.minute());
    format!("{year:04}-{month:02}-{day:02} at {hour:02}:{minute:02} UTC")
}

#[cfg(test)]
mod tests;
