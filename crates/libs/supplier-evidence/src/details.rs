// SPDX-License-Identifier: Apache-2.0
//! The details of an observation. A member a supplier did not send is either null, because readers look for it, or left
//! out.

use ever_pinler_research_provider_api::Observation;
use serde_json::{Map, Value};

/// Builds the details of an observation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details(Map<String, Value>);

impl Details {
    /// None yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A member that is always there. An empty option is null.
    #[must_use]
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.0.insert(name.to_owned(), value.into());
        self
    }

    /// A member that is there only when it is known.
    #[must_use]
    pub fn known(self, name: &str, value: Option<impl Into<Value>>) -> Self {
        match value {
            Some(value) => self.with(name, value),
            None => self,
        }
    }

    /// The members of `others` too. One that both have is taken from `others`.
    #[must_use]
    pub fn and(mut self, others: Self) -> Self {
        self.0.extend(others.0);
        self
    }

    /// The members.
    #[must_use]
    pub const fn members(&self) -> &Map<String, Value> {
        &self.0
    }
}

impl From<Details> for Map<String, Value> {
    fn from(details: Details) -> Self {
        details.0
    }
}

/// An observation without a value and an address.
#[must_use]
pub fn observation(kind: &str, label: impl Into<String>, details: Details) -> Observation {
    Observation {
        kind: kind.to_owned(),
        label: label.into(),
        value: None,
        url: None,
        details: Some(details.into()),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_unknown_member_is_null_or_left_out() {
        let details = Details::new()
            .with("country", "GB")
            .with("language", None::<&str>)
            .known("observedAt", None::<String>)
            .known("place", Some("Leeds"));
        let expected = json!({ "country": "GB", "language": null, "place": "Leeds" });
        assert_eq!(Value::from(details.members().clone()), expected);
    }

    #[test]
    fn a_later_member_replaces_an_earlier_one() {
        let first = Details::new().with("state", "found").with("returned", 2);
        let both = first.and(Details::new().with("state", "partial"));
        let written = observation("rank", "field guide", both);
        let expected = json!({
            "kind": "rank",
            "label": "field guide",
            "value": null,
            "details": { "returned": 2, "state": "partial" },
        });
        assert_eq!(serde_json::to_value(written).expect("JSON"), expected);
    }
}
