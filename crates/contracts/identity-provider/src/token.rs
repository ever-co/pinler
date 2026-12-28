// SPDX-License-Identifier: Apache-2.0
//! A value that opens something.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A code, a key or a token. It travels with a call and is never written into a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct Token(String);

impl Token {
    /// Takes the value in.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value itself. Call it where the value is used, and nowhere earlier.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Token(hidden)")
    }
}

#[cfg(test)]
mod tests {
    use super::Token;

    #[test]
    fn a_token_is_not_printed() {
        let token = Token::new("made-up-value");
        assert_eq!(format!("{token:?}"), "Token(hidden)");
        assert_eq!(token.reveal(), "made-up-value");
        let json = serde_json::to_value(&token).expect("a token");
        assert_eq!(json, "made-up-value");
    }
}
