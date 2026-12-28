// SPDX-License-Identifier: Apache-2.0
//! One line of the results report per entry: where it went, where it stands and since when, and what the last check of
//! a live listing read on its page.

use serde::Serialize;
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::Object;

use crate::entry_views::{route, states, written};
use crate::tables::kinds::State;

/// The kinds of events a listing check writes.
const READINGS: [&str; 2] = ["checked", "linked"];
/// Search engines may skip a link marked with one of these rel words.
const UNFOLLOWED: [&str; 3] = ["nofollow", "ugc", "sponsored"];

/// An event of an entry, as the report reads it.
#[derive(Debug, Clone)]
pub(crate) struct ReportEvent {
    pub(crate) kind: String,
    pub(crate) state: State,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) detail: Option<Map<String, Value>>,
}

/// An entry, as the report reads it.
#[derive(Debug, Clone)]
pub(crate) struct ReportEntry {
    pub(crate) id: String,
    pub(crate) destination_id: String,
    pub(crate) state: State,
    pub(crate) route: Option<String>,
    pub(crate) address: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) last_checked_at: Option<OffsetDateTime>,
}

/// The destination of an entry, while the catalog has it.
#[derive(Debug, Clone)]
pub(crate) struct ReportDestination {
    pub(crate) name: String,
    pub(crate) kind: String,
    pub(crate) method: String,
}

/// When the entry was first sent, and since when it is in its current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Timeline {
    pub(crate) sent_at: Option<OffsetDateTime>,
    pub(crate) state_since: Option<OffsetDateTime>,
}

/// The timeline of an entry from its events, the oldest first. An entry whose last event is in another state has no
/// moment since which it is in its own.
pub(crate) fn timeline(state: State, events: &[ReportEvent]) -> Timeline {
    let mut sent_at = None;
    let mut state_since = None;
    let mut previous = None;
    for event in events {
        if event.kind == "sent" && sent_at.is_none() {
            sent_at = Some(event.created_at);
        }
        if previous != Some(event.state) {
            state_since = Some(event.created_at);
        }
        previous = Some(event.state);
    }
    if previous != Some(state) {
        state_since = None;
    }
    Timeline {
        sent_at,
        state_since,
    }
}

/// The link the last check found on a live listing page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LinkFact {
    pub(crate) found: bool,
    #[schema(nullable = true)]
    pub(crate) href: Option<String>,
    /// The link's rel words, such as nofollow, ugc or sponsored, which search engines may not count.
    pub(crate) rel: Vec<String>,
    /// True when the link has none of the rel words nofollow, ugc and sponsored.
    pub(crate) followed: bool,
}

/// The detail of the last listing check that recorded the wanted reading. Events come oldest first.
fn last_reading(
    events: &[ReportEvent],
    recorded: impl Fn(&Map<String, Value>) -> bool,
) -> Option<&Map<String, Value>> {
    let readings = events
        .iter()
        .filter(|event| READINGS.contains(&event.kind.as_str()));
    let details = readings.filter_map(|event| event.detail.as_ref());
    details.filter(|detail| recorded(detail)).last()
}

/// What a recorded link says. A null link is a page without one; anything else that is not a link counts as unread.
fn link_fact(value: &Value) -> Option<LinkFact> {
    if value.is_null() {
        let none = LinkFact {
            found: false,
            href: None,
            rel: Vec::new(),
            followed: false,
        };
        return Some(none);
    }
    let href = value.get("href")?.as_str()?.to_owned();
    let words = value.get("rel")?.as_array()?;
    let rel: Vec<String> = words
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    let followed = !rel.iter().any(|word| UNFOLLOWED.contains(&word.as_str()));
    Some(LinkFact {
        found: true,
        href: Some(href),
        rel,
        followed,
    })
}

/// What the last check of a live listing read on its page: the link to the product, and whether search engines may
/// index the page. Nothing while the entry is not listed, or when no check read it.
pub(crate) fn listing_facts(
    state: State,
    events: &[ReportEvent],
) -> (Option<LinkFact>, Option<bool>) {
    if state != State::Listed {
        return (None, None);
    }
    let link_reading = last_reading(events, |detail| detail.contains_key("link"));
    let index_reading = last_reading(events, |detail| {
        detail.get("indexable").is_some_and(Value::is_boolean)
    });
    let link = link_reading.and_then(|detail| detail.get("link").and_then(link_fact));
    let indexable =
        index_reading.and_then(|detail| detail.get("indexable").and_then(Value::as_bool));
    (link, indexable)
}

fn link_schema() -> Object {
    written(&json!({
        "type": ["object", "null"],
        "description": "The link the last check found on a live listing page. Found is false when the page has no link to the product's website or repository. Null while the entry is not listed or no check read the page.",
        "properties": {
            "found": { "type": "boolean" },
            "href": { "type": ["string", "null"] },
            "rel": {
                "type": "array",
                "items": { "type": "string" },
                "description": "The link's rel words, such as nofollow, ugc or sponsored, which search engines may not count.",
            },
            "followed": {
                "type": "boolean",
                "description": "True when the link has none of the rel words nofollow, ugc and sponsored.",
            },
        },
        "required": ["found", "href", "rel", "followed"],
    }))
}

/// One line of the results report.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = SubmissionReportLine)]
pub(crate) struct ReportLine {
    #[schema(format = Uuid)]
    submission_id: String,
    destination_id: String,
    /// The destination name, null when the catalog no longer has it.
    #[schema(required = true)]
    destination: Option<String>,
    #[schema(required = true)]
    destination_kind: Option<String>,
    #[schema(required = true)]
    method: Option<String>,
    #[schema(schema_with = states)]
    state: String,
    #[schema(schema_with = route)]
    #[schema(required = true)]
    route: Option<String>,
    /// The pull request, issue, registry, listing or confirmation address recorded for the entry.
    #[schema(required = true)]
    address: Option<String>,
    #[serde(with = "ever_pinler_core::moment")]
    #[schema(value_type = String, format = DateTime)]
    prepared_at: OffsetDateTime,
    /// When the entry was first sent.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    sent_at: Option<OffsetDateTime>,
    /// When the entry reached its current state.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    state_since: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    last_checked_at: Option<OffsetDateTime>,
    #[schema(schema_with = link_schema)]
    #[schema(required = true)]
    link: Option<LinkFact>,
    /// Whether the live listing page lets search engines index it, at the last check that read it. Null while the
    /// entry is not listed or no check read the page.
    #[schema(required = true)]
    indexable: Option<bool>,
}

/// What a stranger may see of a live listing: where it is and when Pinler last saw it.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EvidenceLine {
    /// The destination name, null when the catalog no longer has it.
    #[schema(required = true)]
    pub(crate) destination: Option<String>,
    #[schema(required = true)]
    pub(crate) destination_kind: Option<String>,
    /// The listing or the merged change.
    #[schema(required = true)]
    pub(crate) address: Option<String>,
    /// Since when the entry is listed, null while no event recorded it, as the old answer gave it.
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    pub(crate) listed_since: Option<OffsetDateTime>,
    #[serde(with = "ever_pinler_core::moment::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    #[schema(required = true)]
    pub(crate) last_checked_at: Option<OffsetDateTime>,
}

impl EvidenceLine {
    /// The public part of the line of a listed entry.
    pub(crate) fn of(line: ReportLine) -> Self {
        Self {
            destination: line.destination,
            destination_kind: line.destination_kind,
            address: line.address,
            listed_since: line.state_since,
            last_checked_at: line.last_checked_at,
        }
    }
}

/// The line of an entry with its events, the oldest first, and its destination while the catalog has it.
pub(crate) fn report_line(
    entry: ReportEntry,
    events: &[ReportEvent],
    destination: Option<ReportDestination>,
) -> ReportLine {
    let Timeline {
        sent_at,
        state_since,
    } = timeline(entry.state, events);
    let (link, indexable) = listing_facts(entry.state, events);
    let (destination, destination_kind, method) = match destination {
        Some(found) => (Some(found.name), Some(found.kind), Some(found.method)),
        None => (None, None, None),
    };
    ReportLine {
        submission_id: entry.id,
        destination_id: entry.destination_id,
        destination,
        destination_kind,
        method,
        state: entry.state.word(),
        route: entry.route,
        address: entry.address,
        prepared_at: entry.created_at,
        sent_at,
        state_since,
        last_checked_at: entry.last_checked_at,
        link,
        indexable,
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_golden_cases::{GoldenError, cases, check};
    use sea_orm::ActiveEnum as _;
    use serde_json::{Value, json};
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;

    use super::{
        ReportDestination, ReportEntry, ReportEvent, State, Timeline, listing_facts, report_line,
        timeline,
    };

    fn moment(value: &Value) -> Option<OffsetDateTime> {
        OffsetDateTime::parse(value.as_str()?, &Rfc3339).ok()
    }

    fn word(moment: Option<OffsetDateTime>) -> Value {
        let text = moment.and_then(|moment| ever_pinler_core::moment::text(moment).ok());
        text.map_or(Value::Null, Value::String)
    }

    fn state(value: &Value) -> State {
        let word = value.as_str().unwrap_or_default().to_owned();
        State::try_from_value(&word).unwrap_or_else(|error| panic!("{error}"))
    }

    fn events(value: &Value) -> Vec<ReportEvent> {
        let all = value.as_array().cloned().unwrap_or_default();
        let each = all.iter().map(|event| ReportEvent {
            kind: event["kind"].as_str().unwrap_or_default().to_owned(),
            state: state(&event["state"]),
            created_at: moment(&event["createdAt"]).unwrap_or(OffsetDateTime::UNIX_EPOCH),
            detail: event["detail"].as_object().cloned(),
        });
        each.collect()
    }

    #[test]
    fn an_entry_was_sent_and_stands_where_it_is_since_as_before() -> Result<(), GoldenError> {
        check(
            cases!("submissions/timeline"),
            |(now, all): (Value, Value)| {
                let Timeline {
                    sent_at,
                    state_since,
                } = timeline(state(&now), &events(&all));
                json!({ "sentAt": word(sent_at), "stateSince": word(state_since) })
            },
        )
    }

    #[test]
    fn a_live_listing_reports_its_link_and_index_as_before() -> Result<(), GoldenError> {
        check(
            cases!("submissions/listing-facts"),
            |(now, all): (Value, Value)| {
                let (link, indexable) = listing_facts(state(&now), &events(&all));
                json!({ "link": link, "indexable": indexable })
            },
        )
    }

    #[test]
    fn a_report_line_is_written_as_before() -> Result<(), GoldenError> {
        check(
            cases!("submissions/report-row"),
            |(entry, all, destination): (Value, Value, Value)| {
                let text = |member: &str| entry[member].as_str().map(str::to_owned);
                let read = ReportEntry {
                    id: text("id").unwrap_or_default(),
                    destination_id: text("destinationId").unwrap_or_default(),
                    state: state(&entry["state"]),
                    route: text("route"),
                    address: entry["receipt"]["url"].as_str().map(str::to_owned),
                    created_at: moment(&entry["createdAt"]).unwrap_or(OffsetDateTime::UNIX_EPOCH),
                    last_checked_at: moment(&entry["lastCheckedAt"]),
                };
                let found = destination.as_object().map(|found| ReportDestination {
                    name: found["name"].as_str().unwrap_or_default().to_owned(),
                    kind: found["kind"].as_str().unwrap_or_default().to_owned(),
                    method: found["method"].as_str().unwrap_or_default().to_owned(),
                });
                let line = report_line(read, &events(&all), found);
                serde_json::to_value(line).unwrap_or(Value::Null)
            },
        )
    }
}
