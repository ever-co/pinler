// SPDX-License-Identifier: Apache-2.0
//! How a project speaks.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The tone of a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Tone {
    /// Plain words.
    Plain,
    /// As to somebody one knows.
    Friendly,
    /// With distance.
    Formal,
    /// For people of the trade.
    Technical,
}

/// How a reader is addressed where a language has two ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum FormOfAddress {
    /// As a friend: "du" in German.
    Familiar,
    /// With distance: "Sie" in German.
    Polite,
}

/// How long the texts of this project usually are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum UsualLength {
    /// Short.
    Short,
    /// Medium.
    Medium,
    /// Long.
    Long,
}

/// The voice of a project, as it was saved last. A text that a model writes names the number of the voice it was written
/// with. Changing the voice changes no text that exists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Voice {
    /// Its number, counted up from 1 with each save.
    pub number: u32,
    /// How this project speaks, in one sentence of at most 300 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sentence: Option<String>,
    /// The tone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    /// How a reader is addressed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<FormOfAddress>,
    /// How long a text usually is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<UsualLength>,
    /// Topics to write about, at most 20.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics: Vec<String>,
    /// Topics to leave alone, at most 20.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub topics_to_avoid: Vec<String>,
    /// Words that are never used, at most 20.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words_to_avoid: Vec<String>,
    /// Names that are never mentioned, at most 20.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names_to_avoid: Vec<String>,
    /// How a text is signed, at most 200 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sign_off: Option<String>,
    /// Texts of their own that sound right, at most three of 5,000 characters each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<String>,
}
