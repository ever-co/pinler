// SPDX-License-Identifier: Apache-2.0
//! What a module tells the history of a person.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{Answer, CallError, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::{DeclName, EventType};
use ever_pinler_core::record::RecordRef;
use ever_pinler_events_api::EventEnvelope;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::places::{filled, places_of};

/// The longest sentence of the history, in characters, before its places are filled.
pub const LINE_LENGTH: usize = 200;

/// How many values one entry holds at most.
pub const MAX_ENTRY_VALUES: usize = 10;

/// The words for a record without a title: it is gone, or whoever reads the history may not see it.
const NOT_SHOWN: &str = "something that is not shown";

/// An event that becomes a line in the history of a person: `people.timeline@1`.
///
/// The module `people` hears the event, asks the module that declared this whom it is about, and keeps the entry. One event
/// is one line at most. A module with two sentences for one kind of event declares both, and answers for one of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TimelineDecl {
    /// Its name, such as `emails.clicked`. An entry keeps it, so a better sentence changes the old lines too.
    pub name: DeclName,
    /// The event, one of the same module, because only the owner of an event knows whom it is about.
    pub event: EventType,
    /// What a person reads, such as `Clicked in {record}`. `{record}` is the title of the record as its card says it. Every
    /// other place is one of the values.
    pub sentence: String,
}

/// A line in the history of a person. It holds ids and numbers and no words, so an erased person leaves none behind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TimelineEntry {
    /// The project it happened in.
    pub project: ProjectId,
    /// The person.
    pub contact: ContactId,
    /// When it happened, which can be before the event was sent.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// The record a press on the line opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<RecordRef>,
    /// Whether the person did it, such as an answer. What the team or a program did is not theirs.
    pub by_person: bool,
    /// What fills the other places of the sentence, by the name of the place, at most [`MAX_ENTRY_VALUES`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, TimelineValue>,
}

/// What fills a place of a sentence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum TimelineValue {
    /// A number.
    Number(i64),
    /// The title of another record.
    Record(RecordRef),
}

impl Declaration for TimelineDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("people.timeline", 1);
    type Asked = EventEnvelope;
    /// Nothing when the event is about nobody, or when another sentence fits it.
    type Answer = Option<TimelineEntry>;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if self.event.module() != self.name.module() {
            problems.push(format!("the event {} is of another module", self.event));
        }
        let length = self.sentence.chars().count();
        if self.sentence.trim().is_empty() || length > LINE_LENGTH {
            problems.push(format!("its sentence needs 1 to {LINE_LENGTH} characters"));
        }
        match places_of(&self.sentence) {
            None => problems.push("its sentence has a bracket without the other one".to_owned()),
            Some(places) if places.contains(&"") => {
                problems.push("its sentence has a place without a name".to_owned());
            }
            Some(_) => {}
        }
        problems
    }
}

impl TimelineDecl {
    /// Whether an entry fills the sentence. Whoever keeps the history asks this first, so that no line has a hole in it.
    pub fn check(&self, entry: &TimelineEntry) -> Answer<()> {
        let count = entry.values.len();
        if count > MAX_ENTRY_VALUES {
            let log = format!(
                "{}: an entry has at most {MAX_ENTRY_VALUES} values, and this one has {count}",
                self.name
            );
            return Err(CallError::permanent("wrong_entry", log));
        }
        let places = places_of(&self.sentence).unwrap_or_default();
        let mut each = places.into_iter();
        match each.find(|place| !entry.fills(place)) {
            None => Ok(()),
            Some(place) => {
                let log = format!("{}: nothing fills {{{place}}}", self.name);
                Err(CallError::permanent("wrong_entry", log))
            }
        }
    }

    /// The line as a person reads it. `title` says what a record is called for whoever reads.
    #[must_use]
    pub fn words(
        &self,
        entry: &TimelineEntry,
        title: impl Fn(&RecordRef) -> Option<String>,
    ) -> String {
        let title = |record: &RecordRef| title(record).unwrap_or_else(|| NOT_SHOWN.to_owned());
        filled(&self.sentence, |place| match entry.values.get(place) {
            Some(TimelineValue::Number(number)) => Some(number.to_string()),
            Some(TimelineValue::Record(record)) => Some(title(record)),
            None if place == "record" => entry.record.as_ref().map(title),
            None => None,
        })
    }
}

impl TimelineEntry {
    fn fills(&self, place: &str) -> bool {
        self.values.contains_key(place) || (place == "record" && self.record.is_some())
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::{EventId, WorkspaceId};
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use serde_json::json;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;
    use crate::{TagAdded, TagId};

    const AT: OffsetDateTime = datetime!(2026-12-01 09:00 UTC);

    fn email(number: u128) -> RecordRef {
        let (module, kind) = (
            ModuleId::from_static("emails"),
            RecordKind::from_static("email"),
        );
        RecordRef::new(module, kind, Uuid::from_u128(number))
    }

    fn tagged(sentence: &str) -> TimelineDecl {
        TimelineDecl {
            name: DeclName::from_static("people.tagged"),
            event: EventType::from_static("people.tag.added.v1"),
            sentence: sentence.to_owned(),
        }
    }

    fn entry(values: &[(&str, TimelineValue)]) -> TimelineEntry {
        let values = values.iter().cloned();
        TimelineEntry {
            project: ProjectId(Uuid::from_u128(1)),
            contact: ContactId(Uuid::from_u128(2)),
            at: AT,
            record: Some(email(3)),
            by_person: false,
            values: values
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
        }
    }

    #[test]
    fn a_line_is_declared_and_says_what_contradicts_itself() {
        assert_eq!(TimelineDecl::DECLARATION.to_string(), "people.timeline@1");
        let fine = tagged("Clicked {times} in {record}");
        assert_eq!(fine.problems(), [] as [&str; 0]);
        let foreign = TimelineDecl {
            event: EventType::from_static("delivery.message.sent.v1"),
            ..fine
        };
        let long = "é".repeat(LINE_LENGTH + 1);
        let table = [
            (
                foreign,
                "the event delivery.message.sent.v1 is of another module",
            ),
            (tagged(" "), "its sentence needs 1 to 200 characters"),
            (tagged(&long), "its sentence needs 1 to 200 characters"),
            (
                tagged("Got {record"),
                "its sentence has a bracket without the other one",
            ),
            (tagged("Got {}"), "its sentence has a place without a name"),
        ];
        for (declared, expected) in table {
            assert_eq!(declared.problems(), [expected]);
        }
    }

    #[test]
    fn an_event_becomes_an_entry_or_nothing_and_both_have_a_json_form() {
        let event = TagAdded {
            contact_id: ContactId(Uuid::from_u128(2)),
            project_id: ProjectId(Uuid::from_u128(1)),
            tag_id: TagId(Uuid::from_u128(4)),
        };
        let (id, workspace) = (EventId(Uuid::from_u128(5)), WorkspaceId(Uuid::from_u128(6)));
        let asked = EventEnvelope::wrap(id, AT, Some(workspace), &event).expect("an envelope");
        let written = serde_json::to_value(&asked).expect("JSON");
        let read: <TimelineDecl as Declaration>::Asked =
            serde_json::from_value(written).expect("an envelope");
        assert_eq!(read, asked);

        let answer = Some(entry(&[("times", TimelineValue::Number(3))]));
        let written = serde_json::to_value(&answer).expect("JSON");
        assert_eq!(written["values"], json!({ "times": { "number": 3 } }));
        assert_eq!(written["at"], "2026-12-01T09:00:00Z");
        let read: <TimelineDecl as Declaration>::Answer =
            serde_json::from_value(written).expect("an entry");
        assert_eq!(read, answer);
        let nothing: <TimelineDecl as Declaration>::Answer =
            serde_json::from_value(json!(null)).expect("nothing");
        assert_eq!(nothing, None);
    }

    #[test]
    fn a_line_without_all_its_values_is_not_kept() {
        let line = tagged("Moved {count} from {record} to {other}");
        let other = TimelineValue::Record(email(7));
        let count = TimelineValue::Number(2);
        let full = entry(&[("count", count.clone()), ("other", other)]);
        assert_eq!(line.check(&full), Ok(()));
        let missing = line.check(&entry(&[("count", count.clone())]));
        let refused = missing.expect_err("nothing fills one place");
        assert_eq!(refused.code, "wrong_entry");
        assert_eq!(refused.log, "people.tagged: nothing fills {other}");
        let mut no_record = full.clone();
        no_record.record = None;
        assert!(line.check(&no_record).is_err());
        let mut many = full;
        for number in 0..=MAX_ENTRY_VALUES {
            many.values.insert(format!("more-{number}"), count.clone());
        }
        assert!(line.check(&many).is_err());
    }

    #[test]
    fn a_title_goes_into_a_line_as_it_is() {
        let line = tagged("Moved {count} from {record} to {other}");
        let values = [
            ("count", TimelineValue::Number(1_200)),
            ("other", TimelineValue::Record(email(7))),
        ];
        let entry = entry(&values);
        let title = |record: &RecordRef| (*record == email(3)).then(|| "{other}".to_owned());
        let words = line.words(&entry, title);
        assert_eq!(
            words,
            "Moved 1200 from {other} to something that is not shown"
        );
    }
}
