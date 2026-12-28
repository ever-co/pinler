// SPDX-License-Identifier: Apache-2.0
//! What a watch looks for.

use std::borrow::Cow;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The longest id of a kind, in characters.
const ID_LENGTH: usize = 40;

/// The id of a kind of signal, such as `job-ads`: lower-case words joined by hyphens.
///
/// The kinds are files of the module `signals`, so another version can have more of them and a caller has to live with one
/// it does not know.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SignalKind(Cow<'static, str>);

impl SignalKind {
    /// New job ads of a company.
    pub const JOB_ADS: Self = Self(Cow::Borrowed("job-ads"));
    /// Money a company raised, and who bought whom.
    pub const MONEY: Self = Self(Cow::Borrowed("money"));
    /// The numbers of others, one a day.
    pub const NUMBERS: Self = Self(Cow::Borrowed("numbers"));
    /// A page that reads otherwise than before.
    pub const PAGE: Self = Self(Cow::Borrowed("page"));

    /// The kind of this id, or nothing when it is no id.
    #[must_use]
    pub fn parse(text: impl Into<String>) -> Option<Self> {
        let text = text.into();
        let is_word = |word: &str| {
            let is_plain = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
            !word.is_empty() && word.bytes().all(is_plain)
        };
        let is_id = text.len() <= ID_LENGTH
            && text.starts_with(|first: char| first.is_ascii_lowercase())
            && text.split('-').all(is_word);
        is_id.then_some(Self(Cow::Owned(text)))
    }

    /// The id as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for SignalKind {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl TryFrom<String> for SignalKind {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::parse(text.clone()).ok_or_else(|| format!("'{text}' is no id of a kind of signal"))
    }
}

impl From<SignalKind> for String {
    fn from(kind: SignalKind) -> Self {
        kind.0.into_owned()
    }
}

impl JsonSchema for SignalKind {
    fn schema_name() -> Cow<'static, str> {
        "SignalKind".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
            "maxLength": ID_LENGTH,
            "x-public": "the kinds of signals are files in the repository",
        })
    }
}

/// A text in both languages of Pinler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct InTwo {
    /// English.
    pub en: String,
    /// German.
    pub de: String,
}

/// What stands between a project and a kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Needs {
    /// Nothing: it works now.
    Nothing,
    /// A service under Connections. Without one no tool can read it.
    Service,
    /// The terms of its source are not clear, so it is off until somebody who read them turns it on.
    ClearTerms,
}

/// A kind, as it is in this project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KindHere {
    /// The kind.
    pub kind: SignalKind,
    /// What people call it.
    pub title: InTwo,
    /// What is missing.
    pub needs: Needs,
    /// Whether it can be read without paying anybody.
    pub is_free: bool,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn an_id_is_lower_case_words() {
        for text in ["job-ads", "page", "a1-b2"] {
            assert_eq!(SignalKind::parse(text).expect("an id").as_str(), text);
        }
        let long = "a".repeat(ID_LENGTH + 1);
        for text in ["", "Job-ads", "job ads", "job--ads", "-ads", "1a", &long] {
            assert_eq!(SignalKind::parse(text), None, "{text:?}");
        }
        assert!(serde_json::from_value::<SignalKind>(json!("Ana Silva")).is_err());
        let known = [
            SignalKind::JOB_ADS,
            SignalKind::MONEY,
            SignalKind::NUMBERS,
            SignalKind::PAGE,
        ];
        for kind in known {
            assert_eq!(SignalKind::parse(kind.as_str()), Some(kind));
        }
    }
}
