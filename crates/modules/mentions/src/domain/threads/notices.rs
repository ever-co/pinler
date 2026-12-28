// SPDX-License-Identifier: Apache-2.0
//! What Pinler records so an alert can name it: a reply that needs the person, a draft somebody else wrote, and a
//! mention that appeared or went away.
//!
//! A record names the thread or the pitch by its id and never holds the text of a reply.

use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{Observation, Observed, RecordRun, RunId};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;

use super::kinds::PitchPurpose;
use super::requests::ReplyRequest;
use crate::domain::pitches::kinds::PitchOrigin;

/// The operation of a record of a reply.
pub(crate) const OUTREACH_REPLY: &str = "outreach-reply";
/// The operation of a record of a draft.
pub(crate) const PITCH_DRAFT: &str = "pitch-draft";
/// The operation of a record of a look at a page.
pub(crate) const PLACEMENT_CHECK: &str = "placement-check";

/// The kind of alert of a reply that needs the person.
pub(crate) const NEEDS_YOU: &str = "outreach-needs-you";
/// The kind of alert of a draft.
pub(crate) const DRAFTED: &str = "pitch-drafted";
/// The kind of alert of a mention that appeared.
pub(crate) const MENTION_LIVE: &str = "mention-live";
/// The kind of alert of a mention that went away.
pub(crate) const MENTION_REMOVED: &str = "mention-removed";

/// The record itself: the id the caller chose for it, its project, and when it was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) run: RunId,
    pub(crate) project: ProjectId,
    pub(crate) at: OffsetDateTime,
}

/// A reply an agent put into a thread asks for something only the person decides.
pub(crate) fn needs_you(
    seen: Seen,
    thread: &str,
    reply: &str,
    page: &str,
    requests: &[ReplyRequest],
) -> RecordRun {
    let kinds: Vec<&str> = requests
        .iter()
        .map(|request| request.kind.as_str())
        .collect();
    record(
        seen,
        What {
            capability: OUTREACH_REPLY,
            series: format!("thread:{thread}"),
            trigger: NEEDS_YOU,
            kind: "reply",
            label: "Reply",
            value: "needs-you",
            url: page,
            details: json!({ "threadId": thread, "requests": kinds }),
            input: json!({ "threadId": thread, "replyId": reply }),
        },
    )
}

/// A draft an agent or the writing model took over from somebody else. The later saves of the same writer record
/// nothing, so an agent that polishes its text raises one alert.
pub(crate) fn drafted(
    seen: Seen,
    pitch: &str,
    revision: u32,
    purpose: PitchPurpose,
    writer: PitchOrigin,
    page: &str,
) -> RecordRun {
    record(
        seen,
        What {
            capability: PITCH_DRAFT,
            series: format!("pitch:{pitch}"),
            trigger: DRAFTED,
            kind: "pitch",
            label: "Pitch",
            value: "draft",
            url: page,
            details: json!({ "pitchId": pitch, "purpose": purpose, "writer": writer }),
            input: json!({ "pitchId": pitch, "revision": revision }),
        },
    )
}

/// A page that was agreed names the product now.
pub(crate) fn mention_live(seen: Seen, thread: &str, page: &str) -> RecordRun {
    let details = json!({ "threadId": thread });
    record(seen, placement(thread, page, MENTION_LIVE, "live", details))
}

/// A live mention is gone, with what the person reads about it.
pub(crate) fn mention_removed(
    seen: Seen,
    thread: &str,
    page: &str,
    problem: Option<&str>,
) -> RecordRun {
    let details = json!({ "threadId": thread, "problem": problem });
    record(
        seen,
        placement(thread, page, MENTION_REMOVED, "removed", details),
    )
}

fn placement<'a>(
    thread: &str,
    page: &'a str,
    trigger: &'static str,
    value: &'static str,
    details: Value,
) -> What<'a> {
    What {
        capability: PLACEMENT_CHECK,
        series: format!("placement:{thread}"),
        trigger,
        kind: "mention",
        label: "Mention",
        value,
        url: page,
        details,
        input: json!({ "threadId": thread, "url": page }),
    }
}

/// What was seen, before it becomes a run.
struct What<'a> {
    capability: &'static str,
    series: String,
    trigger: &'static str,
    kind: &'static str,
    label: &'static str,
    value: &'static str,
    url: &'a str,
    details: Value,
    input: Value,
}

fn record(seen: Seen, what: What<'_>) -> RecordRun {
    let observation = Observation {
        kind: what.kind.to_owned(),
        label: what.label.to_owned(),
        value: Some(Observed::Text(what.value.to_owned())),
        url: Some(what.url.to_owned()),
        details: Some(members(what.details)),
    };
    RecordRun {
        id: seen.run,
        project: seen.project,
        capability: what.capability.to_owned(),
        series_key: what.series,
        input: members(what.input),
        observations: vec![observation],
        recommendations: Vec::new(),
        at: seen.at,
        trigger: Some(what.trigger.to_owned()),
    }
}

fn members(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(members) => members,
        _ => Map::new(),
    }
}
