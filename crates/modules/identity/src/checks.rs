// SPDX-License-Identifier: Apache-2.0
//! The members of a sign-in body, checked one after the other in the order the old server checked them, each mistake
//! with the sentence it had: `[body.email] Invalid email address`.

use std::sync::LazyLock;

use ever_pinler_core::problem::Problem;
use regex::Regex;
use serde_json::{Map, Value};

/// An address as the old server took it: no dot at the start or twice in a row, and a domain with a name of at least
/// two letters at its end.
static ADDRESS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let rule = r"^([A-Za-z0-9_'+\-\.]*)[A-Za-z0-9_+\-]@([A-Za-z0-9][A-Za-z0-9\-]*\.)+[A-Za-z]{2,}$";
    Regex::new(rule).ok()
});

/// The members of one body, or of one query.
pub(crate) struct Members<'a> {
    /// `body` or `query`.
    place: &'static str,
    members: &'a Map<String, Value>,
}

impl<'a> Members<'a> {
    pub(crate) const fn of_body(members: &'a Map<String, Value>) -> Self {
        Self {
            place: "body",
            members,
        }
    }

    pub(crate) const fn of_query(members: &'a Map<String, Value>) -> Self {
        Self {
            place: "query",
            members,
        }
    }

    /// A text that must be there.
    pub(crate) fn text(&self, name: &str) -> Result<&'a str, Problem> {
        let value = self.members.get(name);
        match value {
            Some(Value::String(text)) => Ok(text),
            other => Err(self.wrong(name, "string", other)),
        }
    }

    /// A text that may be absent.
    pub(crate) fn optional_text(&self, name: &str) -> Result<Option<&'a str>, Problem> {
        if self.members.contains_key(name) {
            return self.text(name).map(Some);
        }
        Ok(None)
    }

    /// A yes or no that may be absent.
    pub(crate) fn optional_flag(&self, name: &str) -> Result<Option<bool>, Problem> {
        let value = self.members.get(name);
        match value {
            None => Ok(None),
            Some(Value::Bool(flag)) => Ok(Some(*flag)),
            other => Err(self.wrong(name, "boolean", other)),
        }
    }

    /// An address that must be there and look like one.
    pub(crate) fn address(&self, name: &str) -> Result<&'a str, Problem> {
        let text = self.text(name)?;
        if !is_address(text) {
            let message = format!("[{}.{name}] Invalid email address", self.place);
            return Err(invalid(message));
        }
        Ok(text)
    }

    fn wrong(&self, name: &str, expected: &str, got: Option<&Value>) -> Problem {
        let kind = got.map_or("undefined", kind_of);
        let message = format!(
            "[{}.{name}] Invalid input: expected {expected}, received {kind}",
            self.place
        );
        invalid(message)
    }
}

/// The names and values of a query. A name that comes twice has a list of its values, as the old server read it.
pub(crate) fn query_members(query: Option<&str>) -> Map<String, Value> {
    let mut members = Map::new();
    let pairs = url::form_urlencoded::parse(query.unwrap_or_default().as_bytes());
    for (name, value) in pairs {
        let value = Value::String(value.into_owned());
        let entry = members.entry(name.into_owned());
        let entry = entry.or_insert_with(|| Value::Array(Vec::new()));
        if let Value::Array(values) = entry {
            values.push(value);
        }
    }
    for value in members.values_mut() {
        let single = matches!(value, Value::Array(values) if values.len() == 1);
        if single && let Value::Array(values) = value {
            *value = values.remove(0);
        }
    }
    members
}

/// Whether a text is an address the old server took.
pub(crate) fn is_address(text: &str) -> bool {
    let starts_well = !text.starts_with('.') && !text.contains("..");
    let fits = ADDRESS.as_ref().is_some_and(|rule| rule.is_match(text));
    starts_well && fits
}

fn kind_of(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn invalid(message: String) -> Problem {
    Problem::new(400, "VALIDATION_ERROR", message)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn members(value: &Value) -> Map<String, Value> {
        value.as_object().cloned().expect("an object")
    }

    /// The recorded cases "an address that is no address", "no name" and "no address" (`identity/password.json`,
    /// `identity/mail-link.json`), and "a state twice" (`identity/providers.json`).
    #[test]
    fn a_mistake_reads_as_the_old_one() {
        let body = members(&json!({"email": "not-an-address", "count": 3, "flag": "yes"}));
        let body = Members::of_body(&body);
        let message = |problem: Problem| problem.message;
        assert_eq!(
            message(body.address("email").expect_err("no address")),
            "[body.email] Invalid email address"
        );
        let missing = "[body.name] Invalid input: expected string, received undefined";
        assert_eq!(message(body.text("name").expect_err("no name")), missing);
        let number = "[body.count] Invalid input: expected string, received number";
        assert_eq!(
            message(body.optional_text("count").expect_err("a number")),
            number
        );
        let text = "[body.flag] Invalid input: expected boolean, received string";
        assert_eq!(
            message(body.optional_flag("flag").expect_err("a text")),
            text
        );
        let query = members(&json!({"state": ["a", "b"]}));
        let twice = "[query.state] Invalid input: expected string, received array";
        assert_eq!(
            message(Members::of_query(&query).text("state").expect_err("twice")),
            twice
        );
    }

    #[test]
    fn an_address_has_a_name_and_a_domain() {
        for good in [
            "ana@example.test",
            "ANA.Lima+news@mail.example.com",
            "o'neil@example.test",
        ] {
            assert!(is_address(good), "{good}");
        }
        let bad = [
            "not-an-address",
            ".ana@example.test",
            "ana..lima@example.test",
            "ana@example",
            "ana@-x.test",
            "ana.@example.test",
        ];
        for bad in bad {
            assert!(!is_address(bad), "{bad}");
        }
    }
}
