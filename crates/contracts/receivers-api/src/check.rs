// SPDX-License-Identifier: Apache-2.0
//! What keeps a server from starting: an event that leaves and nobody says how, a field that never leaves, two events with
//! one name outside.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::name::{EventType, OutsideName};
use ever_pinler_events_api::{Audience, EventDecl};
use serde_json::Value;

use crate::outside::OutsideEventDecl;

/// Words in the name of a field that never leaves, whatever its type. What belongs to a person or is free text is refused
/// for every event already, see [`personal_data`](ever_pinler_events_api::personal_data). These are the rest: the points of
/// a score, prices of services, links, and what caused an event inside.
pub const NEVER_OUTSIDE: [&str; 9] = [
    "cause", "name", "note", "points", "price", "subject", "text", "title", "url",
];

/// The field that says which project an event is of.
const PROJECT: &str = "projectId";

/// Everything that does not fit together between the events of one module and what it says about them, one sentence each.
#[must_use]
pub fn outside_problems(events: &[EventDecl], said: &[OutsideEventDecl]) -> Vec<String> {
    let mut problems = Vec::new();
    for event in events.iter().filter(|event| leaves(event)) {
        let name = &event.event_type;
        let Some(said) = said.iter().find(|one| one.event == *name) else {
            problems.push(format!(
                "event {name} leaves, and no OutsideEventDecl says how it reads outside"
            ));
            continue;
        };
        problems.extend(project_problem(event, said));
        problems.extend(never(event));
    }
    let leaving: BTreeSet<&EventType> = events
        .iter()
        .filter(|event| leaves(event))
        .map(|event| &event.event_type)
        .collect();
    let silent = said.iter().filter(|one| !leaving.contains(&one.event));
    problems.extend(silent.map(|one| {
        format!(
            "{} is about {}, which does not leave: its audiences lack `Webhooks`, or the module does not send it",
            one.name, one.event
        )
    }));
    problems
}

/// Each name outside that two events of a build have, with both of them.
#[must_use]
pub fn shared_names<'a>(said: impl IntoIterator<Item = &'a OutsideEventDecl>) -> Vec<String> {
    let mut first: BTreeMap<&OutsideName, &EventType> = BTreeMap::new();
    let mut problems = Vec::new();
    for one in said {
        match first.get(&one.outside) {
            Some(other) if **other != one.event => problems.push(format!(
                "{} is the outside name of both {other} and {}",
                one.outside, one.event
            )),
            Some(_) => {}
            None => {
                first.insert(&one.outside, &one.event);
            }
        }
    }
    problems
}

fn leaves(event: &EventDecl) -> bool {
    event.audiences.contains(&Audience::Webhooks)
}

/// A receiver of one project must be able to tell whether an event is of it.
fn project_problem(event: &EventDecl, said: &OutsideEventDecl) -> Option<String> {
    let name = &event.event_type;
    let required = event.schema.get("required").and_then(Value::as_array);
    let is_named = required.is_some_and(|fields| fields.iter().any(|field| field == PROJECT));
    match (is_named, said.of_workspace) {
        (false, false) => Some(format!(
            "event {name} leaves and does not always have a {PROJECT}; give it one, or say that it is `of_workspace`"
        )),
        (true, true) => Some(format!(
            "event {name} always has a {PROJECT}, and {} says that it is of the whole workspace",
            said.name
        )),
        _ => None,
    }
}

fn never(event: &EventDecl) -> Vec<String> {
    let mut fields = BTreeSet::new();
    fields_of(event.schema.as_value(), &mut fields);
    let refused = fields.into_iter().filter_map(|field| {
        let word = words(field)
            .into_iter()
            .find(|word| NEVER_OUTSIDE.contains(&word.as_str()))?;
        let name = &event.event_type;
        Some(format!(
            "event {name} leaves with a field {field} ({word}), which never does"
        ))
    });
    refused.collect()
}

/// The name of every field in a schema, at any depth.
fn fields_of<'a>(schema: &'a Value, fields: &mut BTreeSet<&'a str>) {
    match schema {
        Value::Object(members) => {
            if let Some(Value::Object(own)) = members.get("properties") {
                fields.extend(own.keys().map(String::as_str));
            }
            for member in members.values() {
                fields_of(member, fields);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| fields_of(item, fields)),
        _ => {}
    }
}

/// The words of a field name in small letters: `pricePerCall` has `price`, `per` and `call`.
fn words(field: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    for letter in field.chars() {
        if letter == '_' || letter.is_uppercase() {
            words.push(String::new());
        }
        if letter != '_'
            && let Some(word) = words.last_mut()
        {
            word.extend(letter.to_lowercase());
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::OutsideName;
    use ever_pinler_events_api::Event;
    use ever_pinler_projects_api::ProjectId;
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use super::*;
    use crate::testing::made_up::{LETTER, LetterLost, LetterRead, letter_lost, letter_read};

    const NONE: [&str; 0] = [];

    #[test]
    fn events_and_what_is_said_about_them_fit_together() {
        let events = [EventDecl::of::<LetterRead>(), EventDecl::of::<LetterLost>()];
        assert_eq!(
            outside_problems(&events, &[letter_read(), letter_lost()]),
            NONE
        );
        assert_eq!(outside_problems(&[], &[]), NONE);
    }

    #[test]
    fn an_event_that_leaves_needs_a_word_about_it_and_the_other_way_round() {
        let read = [EventDecl::of::<LetterRead>()];
        let missing = "event letters.letter.read.v1 leaves, and no OutsideEventDecl says how it reads outside";
        assert_eq!(outside_problems(&read, &[]), [missing]);

        let stays = "letters.letter-read-v1 is about letters.letter.read.v1, which does not leave: \
                     its audiences lack `Webhooks`, or the module does not send it";
        let inside = EventDecl {
            audiences: vec![Audience::Parts, Audience::WebApp],
            ..EventDecl::of::<LetterRead>()
        };
        assert_eq!(
            outside_problems(std::slice::from_ref(&inside), &[letter_read()]),
            [stays]
        );
        assert_eq!(outside_problems(&[], &[letter_read()]), [stays]);
        assert_eq!(
            outside_problems(&[inside], &[]),
            NONE,
            "nobody has to explain it"
        );
    }

    #[test]
    fn an_event_says_which_project_it_is_of() {
        let lost = [EventDecl::of::<LetterLost>()];
        let unnamed = OutsideEventDecl {
            of_workspace: false,
            ..letter_lost()
        };
        let problem = "event letters.letter.lost.v1 leaves and does not always have a projectId; \
                       give it one, or say that it is `of_workspace`";
        assert_eq!(outside_problems(&lost, &[unnamed]), [problem]);

        let read = [EventDecl::of::<LetterRead>()];
        let problem = "event letters.letter.read.v1 always has a projectId, \
                       and letters.letter-read-v1 says that it is of the whole workspace";
        assert_eq!(
            outside_problems(&read, &[letter_read().of_workspace()]),
            [problem]
        );
    }

    /// Two fields that a check for free text lets through.
    #[derive(Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct LetterPriced {
        project_id: ProjectId,
        paid: Paid,
        /// Not one of the words, although it begins like one.
        texture: u8,
    }

    #[derive(Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct Paid {
        price_in_cents: u32,
        points: u32,
    }

    impl Event for LetterPriced {
        const TYPE: EventType = EventType::from_static("letters.letter.priced.v1");
        const DESCRIPTION: &'static str = "Somebody paid for a letter.";
        const AUDIENCES: &'static [Audience] = &[Audience::Webhooks];

        fn record(&self) -> Option<Uuid> {
            Some(self.project_id.uuid())
        }
    }

    #[test]
    fn a_field_that_never_leaves_is_named_wherever_it_stands() {
        let priced = LetterPriced {
            project_id: ProjectId(Uuid::from_u128(1)),
            paid: Paid {
                price_in_cents: 90,
                points: 3,
            },
            texture: 1,
        };
        let said = OutsideEventDecl::of(&priced, LETTER, "Somebody paid for a letter.");
        let expected = [
            "event letters.letter.priced.v1 leaves with a field points (points), which never does",
            "event letters.letter.priced.v1 leaves with a field priceInCents (price), which never does",
        ];
        assert_eq!(
            outside_problems(&[EventDecl::of::<LetterPriced>()], &[said]),
            expected
        );
    }

    #[test]
    fn two_events_cannot_share_a_name_outside() {
        let read = OutsideName::from_static("letter.read.v1");
        let both = [
            letter_read().called(read.clone()),
            letter_lost().called(read),
        ];
        let expected = "letter.read.v1 is the outside name of both \
                        letters.letter.read.v1 and letters.letter.lost.v1";
        assert_eq!(shared_names(&both), [expected]);
        assert_eq!(shared_names(&[letter_read(), letter_lost()]), NONE);
        assert_eq!(
            shared_names(&[letter_read(), letter_read()]),
            NONE,
            "named elsewhere"
        );
    }
}
