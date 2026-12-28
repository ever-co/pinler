// SPDX-License-Identifier: Apache-2.0
//! JSON as a page holds it. Its members keep their order, because the first authors are the ones that are kept.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt;

use ever_pinler_text_rules::json::with_whole_characters;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

pub(super) enum Data {
    Null,
    Text(String),
    List(Vec<Data>),
    Node(Node),
    /// A number or a yes or no.
    Other,
}

/// The members of a node in the order they are written. A name that is written twice has the last value.
pub(super) struct Node(Vec<(String, Data)>);

impl Node {
    pub(super) fn members(&self) -> &[(String, Data)] {
        &self.0
    }

    /// The value of a member that has one.
    pub(super) fn get(&self, name: &str) -> Option<&Data> {
        let (_, value) = self.0.iter().find(|(known, _)| known == name)?;
        Some(value).filter(|value| !matches!(value, Data::Null))
    }
}

/// Reads a text, unless it is no JSON.
pub(super) fn read(text: &str) -> Option<Data> {
    serde_json::from_str(&with_whole_characters(text)).ok()
}

impl<'de> Deserialize<'de> for Data {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(DataVisitor)
    }
}

struct DataVisitor;

impl<'de> Visitor<'de> for DataVisitor {
    type Value = Data;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("JSON")
    }

    fn visit_unit<E>(self) -> Result<Data, E> {
        Ok(Data::Null)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Data, E> {
        Ok(Data::Other)
    }

    fn visit_i64<E>(self, _: i64) -> Result<Data, E> {
        Ok(Data::Other)
    }

    fn visit_u64<E>(self, _: u64) -> Result<Data, E> {
        Ok(Data::Other)
    }

    fn visit_f64<E>(self, _: f64) -> Result<Data, E> {
        Ok(Data::Other)
    }

    fn visit_str<E>(self, text: &str) -> Result<Data, E> {
        Ok(Data::Text(text.to_owned()))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut items: A) -> Result<Data, A::Error> {
        let mut list = Vec::new();
        while let Some(item) = items.next_element()? {
            list.push(item);
        }
        Ok(Data::List(list))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Data, A::Error> {
        let mut members: Vec<(String, Data)> = Vec::new();
        let mut places = HashMap::new();
        while let Some((name, value)) = entries.next_entry::<String, Data>()? {
            match places.entry(name) {
                Entry::Occupied(place) => {
                    let place: &usize = place.get();
                    members[*place].1 = value;
                }
                Entry::Vacant(place) => {
                    members.push((place.key().clone(), value));
                    place.insert(members.len() - 1);
                }
            }
        }
        Ok(Data::Node(Node(members)))
    }
}
