// SPDX-License-Identifier: Apache-2.0
//! What the map showed from one point.

use ever_pinler_core::contract::Answer;
use ever_pinler_supplier_evidence::values::{list, number, object, text};
use ever_pinler_supplier_evidence::{Details, found_nothing, safe_link};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Value, json};

use crate::search::Found;

/// Where the place stood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
    Ranked,
    WithoutPosition,
    Absent,
    Unknown,
    NotAttempted,
}

impl State {
    pub(super) const fn words(self) -> &'static str {
        match self {
            Self::Ranked => "ranked",
            Self::WithoutPosition => "matched without position",
            Self::Absent => "absent on returned page",
            Self::Unknown => "unknown",
            Self::NotAttempted => "not attempted",
        }
    }
}

/// What one point showed.
pub(super) struct Reading {
    pub(super) state: State,
    pub(super) rank: Option<u64>,
    pub(super) evidence: Details,
    pub(super) url: Option<String>,
    /// Whether nothing more is sent after it.
    pub(super) is_failure: bool,
}

impl Reading {
    /// Reads the answer to a search for the place with this id.
    pub(super) fn of_answer(answer: Answer<Found>, place_id: &str) -> Self {
        let Ok(found) = answer else {
            let why = "The supplier request did not return usable evidence.";
            return Self::without_a_place(State::Unknown, why).failed();
        };
        let search = Details::new().with("supplierSearchId", named(found.name()));
        if !found.is_complete() {
            let why = "The supplier did not report a successful search.";
            let reading = Self::without_a_place(State::Unknown, why);
            return reading.of(search).failed();
        }
        Self::find(place_id, &found, search)
    }

    /// The reading of a point nobody looked from.
    pub(super) fn of_none() -> Self {
        let why = "Collection stopped after a supplier failure.";
        Self::without_a_place(State::NotAttempted, why)
    }

    /// Looks for the place in the list. Its id decides, because two places may have one name.
    fn find(place_id: &str, found: &Found, search: Details) -> Self {
        if found_nothing(&found.0) {
            return Self::new(State::Absent, search.with("returnedListings", 0));
        }
        let Some(listings) = list(found.get("local_results")) else {
            let why = "No local results array was supplied.";
            return Self::without_a_place(State::Unknown, why).of(search);
        };
        let search = search.with("returnedListings", listings.len());
        let found = listings.iter().find(|listing| id_of(listing) == place_id);
        let Some(found) = found else {
            if listings
                .iter()
                .any(|listing| trim(id_of(listing)).is_empty())
            {
                let why = "At least one listing had no place ID.";
                return Self::without_a_place(State::Unknown, why).of(search);
            }
            return Self::new(State::Absent, search);
        };
        let found = object(Some(found));
        let position = number(found.get("position")).and_then(|position| position.as_u64());
        let position = position.filter(|position| *position > 0);
        let state = if position.is_some() {
            State::Ranked
        } else {
            State::WithoutPosition
        };
        let listing = json!({
            "placeId": place_id,
            "dataId": named(text(found.get("data_id"))),
            "title": named(text(found.get("title"))),
            "coordinates": coordinates(object(found.get("gps_coordinates"))),
        });
        Self {
            rank: position,
            url: safe_link(found.get("website")).map(String::from),
            ..Self::new(state, search.with("listing", listing))
        }
    }

    const fn new(state: State, evidence: Details) -> Self {
        Self {
            state,
            rank: None,
            evidence,
            url: None,
            is_failure: false,
        }
    }

    fn without_a_place(state: State, why: &str) -> Self {
        Self::new(state, Details::new().with("reason", why))
    }

    /// Adds what is known about the search.
    fn of(mut self, search: Details) -> Self {
        self.evidence = self.evidence.and(search);
        self
    }

    const fn failed(mut self) -> Self {
        self.is_failure = true;
        self
    }
}

fn id_of(listing: &Value) -> &str {
    text(object(Some(listing)).get("place_id"))
}

fn named(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.is_empty())
}

fn coordinates(place: &Map<String, Value>) -> Value {
    let degrees = |name: &str, most: f64| {
        let degrees = number(place.get(name))?;
        (-most..=most)
            .contains(&degrees.as_f64()?)
            .then_some(degrees)
    };
    match (degrees("latitude", 90.0), degrees("longitude", 180.0)) {
        (Some(latitude), Some(longitude)) => {
            json!({ "latitude": latitude, "longitude": longitude })
        }
        _ => Value::Null,
    }
}
