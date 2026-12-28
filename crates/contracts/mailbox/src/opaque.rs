// SPDX-License-Identifier: Apache-2.0
//! Texts that only the plugin of a mail service understands: a place, a key, an id. Everybody else keeps them and hands
//! them back.

/// The longest such text, in bytes.
const TEXT_BYTES: usize = 2_000;

/// A text that is empty, too long or more than one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextProblem;

impl TextProblem {
    /// Refuses a text that is empty, too long or more than one line.
    pub fn check(text: &str) -> Result<(), Self> {
        let is_line = !text.is_empty() && !text.chars().any(char::is_control);
        if is_line && text.len() <= TEXT_BYTES {
            return Ok(());
        }
        Err(Self)
    }
}

impl std::fmt::Display for TextProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "must be one line of 1 to {TEXT_BYTES} bytes")
    }
}

impl std::error::Error for TextProblem {}

/// Makes the type of a text that only the plugin of a mail service understands.
#[macro_export]
macro_rules! opaque_text {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(
            Debug,
            Clone,
            PartialEq,
            Eq,
            Hash,
            ::serde::Serialize,
            ::serde::Deserialize,
            ::schemars::JsonSchema,
        )]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// Takes the text of the plugin.
            pub fn new(text: impl Into<String>) -> Result<Self, $crate::TextProblem> {
                let text = text.into();
                $crate::TextProblem::check(&text)?;
                Ok(Self(text))
            }

            /// The text of the plugin.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = $crate::TextProblem;

            fn try_from(text: String) -> Result<Self, Self::Error> {
                Self::new(text)
            }
        }

        impl From<$name> for String {
            fn from(text: $name) -> Self {
                text.0
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MailKey, Place};

    #[test]
    fn a_text_of_a_plugin_is_one_line_that_fits_a_column() {
        assert!(Place::new("17:4021").is_ok());
        assert!(Place::new("a".repeat(TEXT_BYTES)).is_ok());
        for wrong in [String::new(), "a\nb".to_owned(), "a".repeat(TEXT_BYTES + 1)] {
            assert_eq!(Place::new(wrong.clone()), Err(TextProblem));
            let json = serde_json::to_string(&wrong).expect("JSON");
            assert!(serde_json::from_str::<MailKey>(&json).is_err());
        }
    }
}
