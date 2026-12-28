// SPDX-License-Identifier: Apache-2.0
//! Where a look at a sent entry leaves it. The way in reads where the entry stands; this decides what that changes.

use ever_pinler_destination_api::{
    Automation, IssueText, Method, PreparedChange, ProductLink, Receipt, RegistryEntry, Standing,
    Stands,
};
use ever_pinler_destinations::methods::NOT_FOLLOWED;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{RecordRun, RunId};
use ever_pinler_research_data_api::{Observation, Observed};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use crate::tables::kinds::State;

/// An entry that is not followed.
pub(crate) const NOT_SENT: &str = "Only a sent entry can be checked.";
/// The states in which an entry is followed. A thread is followed until it closes; a published server or a listing
/// page while the destination shows it, so a removal shows.
pub(crate) fn followed(receipt: Option<&Receipt>) -> &'static [State] {
    let listing = receipt.is_some_and(|receipt| receipt.kind == "listing");
    if listing {
        &[State::Sent, State::Listed]
    } else {
        &[State::Sent, State::NeedsYou]
    }
}

fn text_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let found = path.iter().try_fold(value, |inner, key| inner.get(key))?;
    found.as_str().filter(|text| !text.is_empty())
}

/// The change of an entry, as far as a look at it needs one. An entry of the first days can lack members a prepared
/// change has today, and is followed all the same.
pub(crate) fn followed_change(change: &Value, destination: &str) -> PreparedChange {
    if let Ok(change) = serde_json::from_value(change.clone()) {
        return change;
    }
    let issue = text_at(change, &["issue", "repository"]);
    let registry = text_at(change, &["registry", "name"]);
    PreparedChange {
        destination_id: destination.to_owned(),
        destination_revision: 0,
        method: Method::None,
        automation: Automation::Prepared,
        repository: text_at(change, &["repository"]).map(str::to_owned),
        base: None,
        branch: None,
        file: None,
        entry: None,
        line: None,
        before: None,
        after: None,
        section: None,
        content: None,
        pull_request: None,
        issue: issue.map(|repository| IssueText {
            repository: repository.to_owned(),
            title: String::new(),
            body: String::new(),
            form: None,
        }),
        form: None,
        checklist: Vec::new(),
        summary: None,
        description: None,
        registry: registry.map(|name| RegistryEntry {
            api: "mcp-registry".to_owned(),
            name: name.to_owned(),
        }),
        agent: None,
    }
}

#[cfg(test)]
mod golden;

/// What a page gave the product: its link, when one was read, and whether search engines may index the page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[expect(
    clippy::option_option,
    reason = "a page read without a link differs from a page read for none"
)]
pub(crate) struct Reading {
    /// The link the page gives the product, or none. Absent when the page was not read for links.
    pub(crate) link: Option<Option<ProductLink>>,
    pub(crate) indexable: Option<bool>,
}

impl Reading {
    fn of(standing: &Standing) -> Self {
        Self {
            link: standing.link.clone(),
            indexable: standing.indexable,
        }
    }
}

/// What a check changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Decision {
    /// Only the time of the check and its error, without an event.
    Noted(Option<String>),
    /// The entry moves to another state, recorded as `checked`. A listing that went away is a removal.
    Moved {
        state: State,
        /// Why, or none for a thread back to waiting.
        reason: Option<String>,
        url: String,
        reading: Reading,
    },
    /// The entry stays listed and the page gives the product another link or index permission, recorded as `linked`.
    Linked { url: String, reading: Reading },
}

impl Decision {
    /// Whether the entry lost its listing.
    pub(crate) fn removes(&self) -> bool {
        matches!(self, Self::Moved { state, .. } if *state == State::Removed)
    }
}

/// What a look at the entry changes, or the sentence when there is nothing to look at. `sent_to` is the address the entry
/// went to, and `recorded` the detail of its latest event that a look wrote.
pub(crate) fn decide(
    state: State,
    sent_to: &str,
    standing: Standing,
    recorded: Option<&Value>,
) -> Result<Decision, String> {
    let next = match standing.stands {
        Stands::NotFollowed => {
            return Err(standing.note.unwrap_or_else(|| NOT_FOLLOWED.to_owned()));
        }
        Stands::Unknown => return Ok(Decision::Noted(standing.note)),
        // Nothing went away while the destination did not show the entry before.
        Stands::Missing if state == State::Sent => return Ok(Decision::Noted(standing.note)),
        Stands::Listed | Stands::Missing => {
            return Ok(move_listing(state, sent_to, standing, recorded));
        }
        Stands::Waiting => State::Sent,
        Stands::NeedsYou => State::NeedsYou,
        Stands::Accepted => State::Accepted,
        Stands::Declined => State::Declined,
    };
    Ok(move_thread(state, next, sent_to, standing, recorded))
}

/// Where a thread leaves the entry. While the entry waits on the person, a newer comment or a new request for changes
/// moves the link to what they must answer; the same question again is no news.
fn move_thread(
    state: State,
    next: State,
    sent_to: &str,
    standing: Standing,
    recorded: Option<&Value>,
) -> Decision {
    let url = standing.url.unwrap_or_else(|| sent_to.to_owned());
    let reason = standing.reason;
    let asked_again = next == State::NeedsYou && {
        let same_url = recorded.and_then(|detail| detail.get("url")) == Some(&json!(url));
        let recorded = recorded.and_then(|detail| detail.get("reason"));
        let same_reason = recorded == Some(&json!(reason));
        !same_url || !same_reason
    };
    if next == state && !asked_again {
        return Decision::Noted(None);
    }
    Decision::Moved {
        state: next,
        reason,
        url,
        reading: Reading::default(),
    }
}

/// An entry checked before the index permission was recorded has nothing to compare either.
fn same_reading(recorded: Option<&Value>, reading: &Reading) -> bool {
    let Some(recorded) = recorded else {
        return false;
    };
    let indexable = recorded.get("indexable").and_then(Value::as_bool);
    if indexable != reading.indexable {
        return false;
    }
    let Some(earlier) = recorded.get("link") else {
        return false;
    };
    let now = reading.link.clone().flatten();
    match (earlier, now) {
        (Value::Null, None) => true,
        (Value::Null, Some(_)) | (_, None) => false,
        (earlier, Some(now)) => {
            let href = earlier.get("href").and_then(Value::as_str);
            let rel = earlier.get("rel").and_then(Value::as_array);
            let rel: Vec<&str> = rel.map_or_else(Vec::new, |rel| {
                rel.iter().filter_map(Value::as_str).collect()
            });
            href == Some(now.href.as_str()) && rel.join(" ") == now.rel.join(" ")
        }
    }
}

/// A listing that shows the product is listed; one that showed it and went away is removed. A page listing also
/// records the link it gives the product and whether search engines may index it, again whenever either changes.
fn move_listing(
    state: State,
    sent_to: &str,
    standing: Standing,
    recorded: Option<&Value>,
) -> Decision {
    let reading = Reading::of(&standing);
    let next = if standing.stands == Stands::Listed {
        State::Listed
    } else {
        State::Removed
    };
    let url = standing.url.unwrap_or_else(|| sent_to.to_owned());
    if next != state {
        return Decision::Moved {
            state: next,
            reason: standing.reason,
            url,
            reading,
        };
    }
    if reading.link.is_none() || same_reading(recorded, &reading) {
        return Decision::Noted(None);
    }
    Decision::Linked { url, reading }
}

/// A listing that went away, kept as a completed listing check of Pinler itself: the record an alert names. Only a
/// removal is recorded, so the history gains one run per listing lost.
pub(crate) fn removal(lost: Lost<'_>, run: RunId, at: OffsetDateTime) -> RecordRun {
    let mut details = Map::new();
    details.insert("destinationId".to_owned(), json!(lost.destination));
    details.insert("reason".to_owned(), json!(lost.reason));
    let observation = Observation {
        kind: "listing".to_owned(),
        label: "Listing".to_owned(),
        value: Some(Observed::Text("removed".to_owned())),
        url: Some(lost.url.to_owned()),
        details: Some(details),
    };
    let mut input = Map::new();
    input.insert("submissionId".to_owned(), json!(lost.entry));
    input.insert("destinationId".to_owned(), json!(lost.destination));
    input.insert("url".to_owned(), json!(lost.url));
    RecordRun {
        id: run,
        project: lost.project,
        capability: LISTING_CHECK.to_owned(),
        series_key: format!("listing:{}", lost.entry),
        input,
        observations: vec![observation],
        recommendations: Vec::new(),
        at,
        trigger: Some(crate::alert_kinds::LISTING_REMOVED.to_string()),
    }
}

/// The capability of the runs that record a lost listing.
pub(crate) const LISTING_CHECK: &str = "listing-check";

/// The entry whose listing went away.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Lost<'a> {
    pub(crate) project: ProjectId,
    /// The id of the entry, as text.
    pub(crate) entry: &'a str,
    pub(crate) destination: &'a str,
    pub(crate) url: &'a str,
    pub(crate) reason: &'a str,
}
