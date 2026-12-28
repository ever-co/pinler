// SPDX-License-Identifier: Apache-2.0
//! The token of a project.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const SHORTEST: usize = 16;
const LONGEST: usize = 64;

/// What the record and the tag of one project hold. It is no secret: whoever can read the site can read it. It is made of
/// letters, digits, `-` and `_`, so it stands in a record and in a page as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct ProofToken(String);

/// Text that is no token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error(
    "a token has {SHORTEST} to {LONGEST} letters, digits, dashes and underscores and nothing else"
)]
pub struct NotAToken;

impl ProofToken {
    /// A token somebody made before.
    ///
    /// # Errors
    ///
    /// [`NotAToken`] when it is too short, too long, or holds another character.
    pub fn new(text: impl Into<String>) -> Result<Self, NotAToken> {
        let text = text.into();
        let is_allowed = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
        let fits = (SHORTEST..=LONGEST).contains(&text.len());
        if fits && text.bytes().all(is_allowed) {
            Ok(Self(text))
        } else {
            Err(NotAToken)
        }
    }

    /// The token as it stands in the record and in the tag.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ProofToken {
    type Error = NotAToken;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::new(text)
    }
}

impl From<ProofToken> for String {
    fn from(token: ProofToken) -> Self {
        token.0
    }
}

impl std::fmt::Display for ProofToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_cannot_break_out_of_the_page_it_stands_in() {
        for text in [
            "\"><script src=//elsewhere.example>",
            "made-up token with spaces",
            "made-up=token=0123456789",
            "short",
            "",
        ] {
            assert_eq!(ProofToken::new(text), Err(NotAToken), "{text}");
        }
        assert_eq!(ProofToken::new("a".repeat(65)), Err(NotAToken));
        let token = ProofToken::new("made-up_token_0123456789").expect("a token");
        assert_eq!(token.to_string(), "made-up_token_0123456789");
    }

    #[test]
    fn json_with_another_text_is_refused() {
        let read = serde_json::from_str::<ProofToken>(r#""made-up_token_0123456789""#);
        assert_eq!(read.expect("a token").as_str(), "made-up_token_0123456789");
        assert!(serde_json::from_str::<ProofToken>(r#""two\nlines of a made-up one""#).is_err());
    }
}
