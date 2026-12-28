// SPDX-License-Identifier: Apache-2.0
//! What a module says about an event that may leave Pinler.

use std::ops::RangeInclusive;

use ever_pinler_core::contract::{ContractRef, Nothing};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::{DeclName, EventType, OutsideName, RecordKind};
use ever_pinler_events_api::Event;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// What a person sends to try a receiver. Nobody can ask for it, so no event has this name outside.
pub const TEST: OutsideName = OutsideName::from_static("pinler.test.v1");

/// What a step of an automation sends to the one receiver it names. Nobody can ask for it either.
pub const STEP: OutsideName = OutsideName::from_static("automation.step.v1");

/// How many characters the sentence of an event has.
pub const SAYS_LENGTH: RangeInclusive<usize> = 10..=120;

/// Where every address of the public API begins.
const API: &str = "/v1/";

/// How one event reads outside: `receivers.outside-event@1`.
///
/// The example is an event as the program makes it, so it always fits the type. What a receiver gets beside it, such as
/// the time and the number of the event, is the same for all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OutsideEventDecl {
    /// Its name, made of the type of the event.
    pub name: DeclName,
    /// The event.
    pub event: EventType,
    /// What it is called outside. A name that was published keeps its meaning: fields are only added, and something
    /// different gets the next number.
    pub outside: OutsideName,
    /// What happened, in a sentence, for the list a person ticks.
    pub says: String,
    /// What kind of record it is about.
    pub record: RecordKind,
    /// Where the newest state of that record can be read, such as `/v1/subscribers/{record}`. Every other place is a field
    /// of the event without its `Id`: `{project}` is `projectId`. None when nothing is left to read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<String>,
    /// There can be a hundred thousand in an hour, so it is ticked by itself and never part of "All events".
    #[serde(default)]
    pub on_its_own: bool,
    /// It can be of the whole workspace and then names no project. Every receiver that ticked it gets it.
    #[serde(default)]
    pub of_workspace: bool,
    /// A made-up one.
    pub example: ExampleEvent,
}

/// A made-up event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExampleEvent {
    /// The record it is about.
    pub record: Option<Uuid>,
    /// Its data, as the module writes it.
    pub data: Value,
}

impl Declaration for OutsideEventDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("receivers.outside-event", 1);
    type Asked = Nothing;
    type Answer = Nothing;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if !is_sentence(&self.says) {
            let (least, most) = (SAYS_LENGTH.start(), SAYS_LENGTH.end());
            problems.push(format!(
                "its sentence needs {least} to {most} characters, a capital letter first and a full stop at the end"
            ));
        }
        if [TEST, STEP].contains(&self.outside) {
            let taken = &self.outside;
            problems.push(format!(
                "outside it is called {taken}, which nobody can ask for"
            ));
        }
        if self.example.record.is_none() {
            problems.push("its example is about no record".to_owned());
        }
        if !self.example.data.is_object() {
            problems.push("its example has no fields".to_owned());
        }
        problems.extend(self.address_problem());
        problems
    }
}

impl OutsideEventDecl {
    /// The event of this example, about a record of this kind, with the sentence a person reads. It keeps its name outside.
    #[must_use]
    pub fn of<E: Event>(example: &E, record: RecordKind, says: &str) -> Self {
        Self {
            name: DeclName::from(&E::TYPE),
            event: E::TYPE,
            outside: OutsideName::from(E::TYPE),
            says: says.to_owned(),
            record,
            read_at: None,
            on_its_own: false,
            of_workspace: false,
            example: ExampleEvent {
                record: example.record(),
                data: serde_json::to_value(example).unwrap_or_default(),
            },
        }
    }

    /// It is called this outside, because a site knows it by that name.
    #[must_use]
    pub fn called(self, outside: OutsideName) -> Self {
        Self { outside, ..self }
    }

    /// The newest state of its record can be read here, see [`read_at`](Self#structfield.read_at).
    #[must_use]
    pub fn read_at(self, address: &str) -> Self {
        Self {
            read_at: Some(address.to_owned()),
            ..self
        }
    }

    /// It is ticked by itself, see [`on_its_own`](Self#structfield.on_its_own).
    #[must_use]
    pub fn on_its_own(self) -> Self {
        Self {
            on_its_own: true,
            ..self
        }
    }

    /// It can be of the whole workspace, see [`of_workspace`](Self#structfield.of_workspace).
    #[must_use]
    pub fn of_workspace(self) -> Self {
        Self {
            of_workspace: true,
            ..self
        }
    }

    /// Where the record of an event with this data can be read, or nothing when there is no such address or the event does
    /// not fill it.
    #[must_use]
    pub fn address_of(&self, record: Uuid, data: &Value) -> Option<String> {
        let address = self.read_at.as_deref()?;
        let filled = address.split('/').map(|part| match place(part) {
            Some(name) => id_of(name, record, data).map(|id| id.to_string()),
            None => Some(part.to_owned()),
        });
        let parts: Option<Vec<String>> = filled.collect();
        parts.map(|parts| parts.join("/"))
    }

    fn address_problem(&self) -> Option<String> {
        let address = self.read_at.as_deref()?;
        if !address.starts_with(API) {
            return Some(format!("its address does not begin with {API}"));
        }
        let example = &self.example;
        let mut places = address.split('/').filter_map(place);
        let empty = places.find(|name| id_of(name, Uuid::nil(), &example.data).is_none())?;
        Some(format!("nothing in its example fills {{{empty}}}"))
    }
}

/// The name of a part of an address that stands in brackets.
fn place(part: &str) -> Option<&str> {
    part.strip_prefix('{')?.strip_suffix('}')
}

/// What fills a place: the record itself, or the field of the event with its name.
fn id_of(name: &str, record: Uuid, data: &Value) -> Option<Uuid> {
    if name == "record" {
        return Some(record);
    }
    let field = data.get(format!("{name}Id"))?;
    Uuid::parse_str(field.as_str()?).ok()
}

fn is_sentence(text: &str) -> bool {
    SAYS_LENGTH.contains(&text.chars().count())
        && text.starts_with(char::is_uppercase)
        && text.ends_with('.')
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::made_up::{LetterRead, letter_read};

    #[test]
    fn an_event_keeps_its_name_until_it_is_given_another_one() {
        let said = letter_read();
        assert_eq!(said.problems(), [] as [String; 0]);
        assert_eq!(said.name.as_str(), "letters.letter-read-v1");
        assert_eq!(said.outside.as_str(), "letters.letter.read.v1");
        let known = OutsideName::from_static("letter.read.v1");
        let renamed = letter_read().called(known.clone());
        assert_eq!((&renamed.outside, &renamed.event), (&known, &said.event));
        assert_eq!(renamed.problems(), [] as [String; 0]);
    }

    #[test]
    fn the_address_of_a_record_is_filled_from_the_event() {
        let said = letter_read().read_at("/v1/projects/{project}/letters/{letter}/{record}");
        let (letter, reading) = (Uuid::from_u128(7), Uuid::from_u128(8));
        let data = json!({ "projectId": Uuid::from_u128(6), "letterId": letter });
        let address = said.address_of(reading, &data);
        let expected = format!(
            "/v1/projects/{}/letters/{letter}/{reading}",
            Uuid::from_u128(6)
        );
        assert_eq!(address, Some(expected));
        for lacking in [
            json!({ "projectId": Uuid::from_u128(6) }),
            json!({ "projectId": Uuid::from_u128(6), "letterId": "../../keys" }),
            json!({ "projectId": Uuid::from_u128(6), "letterId": 7 }),
        ] {
            assert_eq!(said.address_of(reading, &lacking), None, "{lacking}");
        }
        assert_eq!(letter_read().address_of(reading, &data), None, "no address");
    }

    #[test]
    fn every_mistake_is_named() {
        let short = "its sentence needs 10 to 120 characters, a capital letter first and a full stop at the end";
        let said = letter_read;
        let long = format!("{}.", "A".repeat(120));
        let table = [
            (
                OutsideEventDecl {
                    says: "Read.".to_owned(),
                    ..said()
                },
                short,
            ),
            (
                OutsideEventDecl {
                    says: "somebody read a letter.".to_owned(),
                    ..said()
                },
                short,
            ),
            (
                OutsideEventDecl {
                    says: "Somebody read a letter".to_owned(),
                    ..said()
                },
                short,
            ),
            (
                OutsideEventDecl {
                    says: long,
                    ..said()
                },
                short,
            ),
            (
                said().called(TEST),
                "outside it is called pinler.test.v1, which nobody can ask for",
            ),
            (
                said().called(STEP),
                "outside it is called automation.step.v1, which nobody can ask for",
            ),
            (
                said().read_at("https://pinler.example/{record}"),
                "its address does not begin with /v1/",
            ),
            (
                said().read_at("/v1/rooms/{room}"),
                "nothing in its example fills {room}",
            ),
        ];
        for (wrong, problem) in table {
            assert_eq!(wrong.problems(), [problem], "{wrong:?}");
        }
        let empty = LetterRead::about_nothing();
        let lost = OutsideEventDecl::of(&empty, said().record, "Somebody read a letter.");
        assert_eq!(lost.problems(), ["its example is about no record"]);
    }

    #[test]
    fn it_reads_back_what_it_wrote() {
        let said = letter_read().read_at("/v1/letters/{record}").on_its_own();
        let written = serde_json::to_value(&said).expect("JSON");
        assert_eq!(written["event"], "letters.letter.read.v1");
        assert_eq!(written["on_its_own"], true);
        let back: OutsideEventDecl = serde_json::from_value(written).expect("the same");
        assert_eq!(back, said);
    }
}
