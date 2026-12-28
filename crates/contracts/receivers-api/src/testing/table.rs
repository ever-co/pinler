// SPDX-License-Identifier: Apache-2.0
//! The table of the events that leave, `data/events-out.yaml`, and how a declaration differs from it.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::name::{EventType, OutsideName, RecordKind};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::OutsideEventDecl;

const TABLE: &str = include_str!("../../data/events-out.yaml");

#[derive(Debug, Deserialize)]
struct Table {
    events: BTreeMap<OutsideName, Row>,
}

#[derive(Debug, Deserialize)]
struct Row {
    inside: Option<EventType>,
    says: String,
    record: RecordKind,
    read_at: Option<String>,
    #[serde(default)]
    on_its_own: bool,
    #[serde(default)]
    of_workspace: bool,
    data: Value,
}

/// Where the declarations of a module and the table differ, one sentence each. It names what the module does not declare
/// and the table has too, so the test of a module asks for an empty list. An example may have other ids than the table, and
/// its project stands in the table only where it belongs to the event alone.
#[must_use]
pub fn differences_from_table(said: &[OutsideEventDecl]) -> Vec<String> {
    let table: Table = serde_saphyr::from_str(TABLE).expect("the table of the events that leave");
    let modules: BTreeSet<&str> = said.iter().map(|one| one.event.module()).collect();
    let mut differences = Vec::new();
    for one in said {
        match table.events.get(&one.outside) {
            None => differences.push(format!("{} is not in the table", one.outside)),
            Some(row) => differences.extend(row.differences(one)),
        }
    }
    for (outside, row) in &table.events {
        let inside = row.inside(outside);
        let module = inside.split_once('.').map_or(inside, |(module, _)| module);
        if modules.contains(module) && !said.iter().any(|one| one.outside == *outside) {
            differences.push(format!("{outside} is in the table and not declared"));
        }
    }
    differences
}

impl Row {
    fn inside<'a>(&'a self, outside: &'a OutsideName) -> &'a str {
        let inside = self.inside.as_ref().map(EventType::as_str);
        inside.unwrap_or_else(|| outside.as_str())
    }

    fn differences(&self, said: &OutsideEventDecl) -> Vec<String> {
        let mut differences = Vec::new();
        let mut compare = |what: &str, table: &str, code: &str| {
            if table != code {
                let name = &said.outside;
                differences.push(format!(
                    "{name}: {what} is {table} in the table and {code} in the code"
                ));
            }
        };
        compare(
            "the name inside",
            self.inside(&said.outside),
            said.event.as_str(),
        );
        compare("the sentence", &self.says, &said.says);
        compare("the record", self.record.as_str(), said.record.as_str());
        let nowhere = "nowhere";
        let (table, code) = (self.read_at.as_deref(), said.read_at.as_deref());
        compare(
            "the address",
            table.unwrap_or(nowhere),
            code.unwrap_or(nowhere),
        );
        let word = |is: bool| if is { "true" } else { "false" };
        compare("on_its_own", word(self.on_its_own), word(said.on_its_own));
        compare(
            "of_workspace",
            word(self.of_workspace),
            word(said.of_workspace),
        );
        let (table, code) = (
            plain(&self.data),
            plain(&without_project(&said.example.data)),
        );
        compare("the example", &table.to_string(), &code.to_string());
        differences
    }
}

/// The data of an event beside its project, which every event has in the same place outside.
fn without_project(data: &Value) -> Value {
    let mut data = data.clone();
    if let Value::Object(fields) = &mut data {
        fields.remove("projectId");
    }
    data
}

/// The same with every id made equal.
fn plain(value: &Value) -> Value {
    match value {
        Value::String(text) if Uuid::parse_str(text).is_ok() => Value::from("an id"),
        Value::Array(items) => items.iter().map(plain).collect(),
        Value::Object(fields) => {
            let fields = fields
                .iter()
                .map(|(name, value)| (name.clone(), plain(value)));
            Value::Object(fields.collect())
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::DeclName;

    use super::*;
    use crate::outside_events;
    use crate::testing::made_up::letter_read;

    #[test]
    fn a_declaration_that_differs_is_told_where() {
        let foreign = differences_from_table(&[letter_read()]);
        assert_eq!(foreign, ["letters.letter.read.v1 is not in the table"]);

        let [stopped] = <[_; 1]>::try_from(outside_events()).expect("one event");
        let mut other = OutsideEventDecl {
            says: "A receiver stopped.".to_owned(),
            read_at: None,
            on_its_own: true,
            of_workspace: false,
            ..stopped
        };
        other.example.data["why"] = Value::from("gone");
        let name = "receivers.receiver.stopped.v1";
        let expected = [
            "the sentence is A receiver was switched off, because it did not take events for days. in the table and \
             A receiver stopped. in the code",
            "the address is /v1/event-receivers/{record} in the table and nowhere in the code",
            "on_its_own is false in the table and true in the code",
            "of_workspace is true in the table and false in the code",
            r#"the example is {"receiverId":"an id","why":"not-taken"} in the table and {"receiverId":"an id","why":"gone"} in the code"#,
        ];
        let expected = expected.map(|difference| format!("{name}: {difference}"));
        assert_eq!(differences_from_table(&[other.clone()]), expected);

        let forgotten = OutsideEventDecl {
            name: DeclName::from_static("receivers.other"),
            outside: OutsideName::from_static("receivers.other.v1"),
            ..other
        };
        let expected = [
            "receivers.other.v1 is not in the table",
            "receivers.receiver.stopped.v1 is in the table and not declared",
        ];
        assert_eq!(differences_from_table(&[forgotten]), expected);
    }
}
