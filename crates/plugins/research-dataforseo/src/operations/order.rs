// SPDX-License-Identifier: Apache-2.0
//! The order in which the supplier wrote its figures of a domain. A person reads them in that order, and a JSON object
//! that was read keeps none.

use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Reply {
    tasks: Vec<Task>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Task {
    result: Vec<Found>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Found {
    items: Vec<Item>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Item {
    metrics: Metrics,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Metrics {
    organic: Names,
}

/// The names of an object's members, one after the other.
#[derive(Default)]
struct Names(Vec<String>);

impl<'de> Deserialize<'de> for Names {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(NamesOf)
    }
}

struct NamesOf;

impl<'de> Visitor<'de> for NamesOf {
    type Value = Names;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("an object")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut members: A) -> Result<Names, A::Error> {
        let mut names = Vec::new();
        while let Some((name, IgnoredAny)) = members.next_entry()? {
            names.push(name);
        }
        Ok(Names(names))
    }
}

/// The names of the organic figures of each row, as they stand in the answer. An answer of another form has none.
pub(super) fn organic_figures(body: &[u8]) -> Vec<Vec<String>> {
    let reply: Reply = serde_json::from_slice(body).unwrap_or_default();
    let first = reply.tasks.into_iter().next().unwrap_or_default();
    let found = first.result.into_iter().next().unwrap_or_default();
    let items = found.items.into_iter();
    items.map(|item| item.metrics.organic.0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figures_keep_the_order_they_were_written_in() {
        let body = br#"{"tasks":[{"id":"\ud83d","result":[{"items":[
            {"metrics":{"paid":{"a":1},"organic":{"pos_1":2,"etv":null,"count":{"b":[1]}}}},
            {"metrics":{"organic":{}}},
            {"metrics":{"organic":{"is_new":1,"count":3}}}
        ]}]}]}"#;
        let expected = [
            vec!["pos_1", "etv", "count"],
            vec![],
            vec!["is_new", "count"],
        ];
        assert_eq!(organic_figures(body), expected);
    }

    #[test]
    fn another_form_has_no_order() {
        for body in [
            "",
            "[]",
            "{}",
            r#"{"tasks":[]}"#,
            r#"{"tasks":[{"result":null}]}"#,
            r#"{"tasks":[{"result":[{"items":[{"metrics":{"organic":null}}]}]}]}"#,
        ] {
            assert!(organic_figures(body.as_bytes()).is_empty(), "{body}");
        }
    }
}
