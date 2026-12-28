// SPDX-License-Identifier: Apache-2.0
//! How a text looks.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::block::PictureId;
use crate::check::Wrong;

/// The longest name readers see, in characters.
pub const NAME_LENGTH: usize = 120;

/// A colour, such as `#0D6DFF`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend("pattern" = "^#[0-9A-Fa-f]{6}$"))]
pub struct Colour(String);

/// A text that is no colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoColour;

impl std::fmt::Display for NoColour {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a colour, such as #0D6DFF")
    }
}

impl std::error::Error for NoColour {}

impl Colour {
    /// Reads one. Small letters become capitals, so two that are alike are equal.
    pub fn parse(text: &str) -> Result<Self, NoColour> {
        let digits = text.strip_prefix('#').ok_or(NoColour)?;
        let is_colour = digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        let read = || Self(text.to_ascii_uppercase());
        is_colour.then(read).ok_or(NoColour)
    }

    /// The colour with its sign.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for Colour {
    type Error = NoColour;

    fn try_from(text: String) -> Result<Self, NoColour> {
        Self::parse(&text)
    }
}

impl From<Colour> for String {
    fn from(colour: Colour) -> Self {
        colour.0
    }
}

/// What the owner of a text has of its own. Everything else is taken from the brand kit of the project, as it is when
/// the version is saved: the face, the legal name, the postal address and the lines of the footer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct OwnBrand {
    /// The name readers know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<PictureId>,
    /// The colour of buttons and links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_colour: Option<Colour>,
}

impl OwnBrand {
    pub(crate) fn check(&self, wrong: &mut Wrong) {
        let Some(name) = &self.name else { return };
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            wrong.add("brand.name", "must be one line of text");
        }
        wrong.length("brand.name", name, NAME_LENGTH);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_has_six_digits() {
        let blue = Colour::parse("#0d6dff").expect("a colour");
        assert_eq!(blue.as_str(), "#0D6DFF");
        for wrong in ["", "0D6DFF", "#0D6DF", "#0D6DFF0", "#0D6DFG", "red"] {
            assert_eq!(Colour::parse(wrong), Err(NoColour), "{wrong}");
        }
    }
}
