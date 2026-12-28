// SPDX-License-Identifier: Apache-2.0
//! The names a text uses for what is filled in later.

use std::borrow::Cow;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The link that takes somebody off the list. Whoever sends fills it in, so nobody gives it with a filling.
pub const WAY_OUT: &str = "links.unsubscribe";

/// Where the address of a person comes from, in words. The footer of a letter says it, so whoever writes one gives this
/// value with each person, from the proof for the letter.
pub const WHERE_FROM: &str = "address.where_from";

const FIELD_LENGTH: usize = 100;

/// A field that a text names, for example `contact.first_name`: two or three words with a dot between them.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(extend(
    "pattern" = "^[a-z][a-z0-9]*([_-][a-z0-9]+)*(\\.[a-z0-9]+([_-][a-z0-9]+)*){1,2}$"
))]
pub struct FieldName(Cow<'static, str>);

/// A text that names no field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoFieldName;

impl std::fmt::Display for NoFieldName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("must be a field, such as contact.first_name")
    }
}

impl std::error::Error for NoFieldName {}

impl FieldName {
    /// A name written in code. Used in a constant, a wrong one does not compile:
    ///
    /// ```
    /// use ever_pinler_templates_api::FieldName;
    /// const NAME: FieldName = FieldName::from_static("contact.first_name");
    /// assert_eq!(NAME.as_str(), "contact.first_name");
    /// ```
    ///
    /// ```compile_fail
    /// use ever_pinler_templates_api::FieldName;
    /// const NAME: FieldName = FieldName::from_static("First name");
    /// ```
    ///
    /// # Panics
    /// When the text names no field.
    #[must_use]
    pub const fn from_static(text: &'static str) -> Self {
        assert!(is_field(text.as_bytes()), "names no field");
        Self(Cow::Borrowed(text))
    }

    /// Reads one.
    pub fn parse(text: impl Into<String>) -> Result<Self, NoFieldName> {
        let text = text.into();
        let is_name = is_field(text.as_bytes());
        is_name.then_some(Self(text.into())).ok_or(NoFieldName)
    }

    /// The name as a text writes it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Two or three names of small letters and digits, the first with a letter in front. Between two names stands one dot, and
/// inside a name one `_` or `-` at a time.
const fn is_field(text: &[u8]) -> bool {
    if text.is_empty() || text.len() > FIELD_LENGTH || !text[0].is_ascii_lowercase() {
        return false;
    }
    let (mut at, mut dots, mut after_a_sign) = (0, 0, false);
    while at < text.len() {
        match text[at] {
            b'a'..=b'z' | b'0'..=b'9' => after_a_sign = false,
            b'.' | b'_' | b'-' if !after_a_sign => {
                after_a_sign = true;
                if text[at] == b'.' {
                    dots += 1;
                }
            }
            _ => return false,
        }
        at += 1;
    }
    !after_a_sign && (dots == 1 || dots == 2)
}

impl TryFrom<String> for FieldName {
    type Error = NoFieldName;

    fn try_from(text: String) -> Result<Self, NoFieldName> {
        Self::parse(text)
    }
}

impl From<FieldName> for String {
    fn from(name: FieldName) -> Self {
        name.0.into_owned()
    }
}

impl std::fmt::Display for FieldName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_has_two_or_three_names() {
        for good in [
            "contact.first_name",
            "links.optin_ever_newsletter",
            "emails.last-clicked",
            "contact.custom.plan_2",
            WAY_OUT,
            WHERE_FROM,
        ] {
            assert!(FieldName::parse(good).is_ok(), "{good}");
        }
        for wrong in [
            "",
            "name",
            "contact.",
            ".name",
            "contact.First",
            "contact.first name",
            "contact.first__name",
            "2contact.name",
            "a.b.c.d",
            "contact.name|x",
        ] {
            assert_eq!(FieldName::parse(wrong), Err(NoFieldName), "{wrong}");
        }
        assert!(FieldName::parse(format!("a.{}", "b".repeat(98))).is_ok());
        assert!(FieldName::parse(format!("a.{}", "b".repeat(99))).is_err());
    }
}
