// SPDX-License-Identifier: Apache-2.0
//! Rows as the old code gave them to its views. Their ids are short words, which no id of a table is.

use ever_pinler_core::moment;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

const IDS: [&str; 6] = ["p-1", "q-1", "q-2", "q-3", "t-1", "r-1"];

/// A moment as the old files write it.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Moment(#[serde(with = "moment")] pub(crate) OffsetDateTime);

/// A row, or a part of one.
#[derive(Deserialize)]
pub(crate) struct Row(Value);

impl Row {
    /// A member of the row. One that is not there reads as null.
    pub(crate) fn get<T: DeserializeOwned>(&self, name: &str) -> T {
        let value = self.0.get(name).cloned().unwrap_or_default();
        serde_json::from_value(value).unwrap_or_else(|error| panic!("{name}: {error}"))
    }

    pub(crate) fn id(&self, name: &str) -> Uuid {
        id_of_word(&self.get::<String>(name))
    }

    pub(crate) fn time(&self, name: &str) -> OffsetDateTime {
        self.get::<Moment>(name).0
    }

    pub(crate) fn time_if_any(&self, name: &str) -> Option<OffsetDateTime> {
        self.get::<Option<Moment>>(name).map(|moment| moment.0)
    }
}

fn id_of_word(word: &str) -> Uuid {
    let place = IDS.iter().position(|id| *id == word);
    let place = place.unwrap_or_else(|| panic!("an unknown id: {word}"));
    Uuid::from_u128(place as u128)
}

/// An answer with the short ids of the old rows.
pub(crate) fn with_old_ids(view: &impl Serialize) -> Value {
    let mut text = serde_json::to_string(view).expect("a view");
    for word in IDS {
        text = text.replace(&id_of_word(word).to_string(), word);
    }
    serde_json::from_str(&text).expect("JSON")
}
