// SPDX-License-Identifier: Apache-2.0
//! The language of a text or a person.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A language, such as `de` or `pt-BR`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("pattern" = "^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$"))]
pub struct Language(String);

/// A text that is no language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoLanguage;

impl std::fmt::Display for NoLanguage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a language, such as de or pt-BR")
    }
}

impl std::error::Error for NoLanguage {}

impl Language {
    /// Reads one.
    pub fn parse(text: impl Into<String>) -> Result<Self, NoLanguage> {
        let text = text.into();
        let mut parts = text.split('-');
        let first = parts.next().unwrap_or_default();
        let is_first =
            matches!(first.len(), 2 | 3) && first.bytes().all(|byte| byte.is_ascii_lowercase());
        let is_part = |part: &str| {
            (2..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        };
        let is_language = is_first && parts.all(is_part);
        is_language.then_some(Self(text)).ok_or(NoLanguage)
    }

    /// The language as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Language {
    type Error = NoLanguage;

    fn try_from(text: String) -> Result<Self, NoLanguage> {
        Self::parse(text)
    }
}

impl From<Language> for String {
    fn from(language: Language) -> Self {
        language.0
    }
}

impl std::fmt::Display for Language {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_read_as_people_write_it() {
        for good in ["de", "pt-BR", "zh-Hant-TW", "fil"] {
            assert!(Language::parse(good).is_ok(), "{good}");
        }
        for wrong in ["", "DE", "german", "de_DE", "de-", "d1"] {
            assert_eq!(Language::parse(wrong), Err(NoLanguage), "{wrong}");
        }
    }
    #[test]
    fn the_schema_carries_the_rule() {
        let schema = serde_json::to_value(schemars::schema_for!(Language)).expect("a schema");
        assert_eq!(schema["type"], "string");
        assert_eq!(schema["pattern"], "^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$");
    }
}
