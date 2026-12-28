// SPDX-License-Identifier: Apache-2.0
//! Who is no visitor: the words of offers nobody asked for, and programs that open a page by themselves.

use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::phrase::{Phrases, Said};
use crate::unread::{Unread, yaml};

/// Why a phrase looks like spam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SpamReason {
    /// Links and visitors for sale.
    LinksForSale,
    /// Money without work, loans, lotteries.
    EasyMoney,
    /// Betting.
    Betting,
    /// Medicine without a doctor.
    Medicine,
    /// Offers of a sexual kind.
    Adult,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Phrases of offers nobody asked for")]
struct SpamFile {
    /// The phrases, by language and reason.
    #[schemars(length(min = 1))]
    phrases: Vec<SpamEntry>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SpamEntry {
    /// The language of the phrases. They are looked for in every answer.
    #[serde(rename = "language")]
    _language: Language,
    /// Why they are on the list.
    reason: SpamReason,
    /// Phrases an honest visitor hardly writes. A star at the beginning or the end of a word stands for more letters.
    #[schemars(length(min = 1))]
    words: Vec<String>,
}

/// The file `spam-words.yaml`, ready to be asked.
#[derive(Debug, Clone)]
pub struct SpamWords(Vec<(SpamReason, Phrases)>);

impl SpamWords {
    /// The phrases of a file.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let file: SpamFile = yaml(text)?;
        let read = |one: SpamEntry| {
            let words = Phrases::read(&one.words).map_err(Unread)?;
            Ok((one.reason, words))
        };
        let entries: Result<_, Unread> = file.phrases.into_iter().map(read).collect();
        Ok(Self(entries?))
    }

    /// The JSON Schema of the file.
    #[must_use]
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(SpamFile)
    }

    /// The first reason to take a text for spam. A phrase the form itself uses says nothing, so the words of the form are
    /// given as well.
    #[must_use]
    pub fn first_in(&self, text: &str, words_of_the_form: &str) -> Option<SpamReason> {
        let (said, asked) = (Said::read(text), Said::read(words_of_the_form));
        let is_spam = |(_, words): &&(SpamReason, Phrases)| {
            said.has(words) && said.has(&words.missing_in(&asked))
        };
        let found = self.0.iter().find(is_spam)?;
        Some(found.0)
    }
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Programs that open a page by themselves")]
struct RobotFile {
    /// Parts of the name a program gives itself.
    #[schemars(length(min = 1))]
    robots: Vec<RobotEntry>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct RobotEntry {
    /// The part, in small letters. It counts wherever it stands in the name.
    #[schemars(regex(pattern = "^[a-z0-9][a-z0-9 ./_-]{2,40}$"))]
    part: String,
    /// What such programs do.
    #[serde(rename = "because")]
    _because: String,
    /// Names that hold the part and belong to browsers of people.
    #[serde(default)]
    unless: Vec<String>,
}

/// The file `robots.yaml`, ready to be asked.
#[derive(Debug, Clone)]
pub struct Robots(Vec<(String, Vec<String>)>);

impl Robots {
    /// The programs of a file.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let file: RobotFile = yaml(text)?;
        let is_small = |part: &str| part.len() >= 3 && part == part.to_ascii_lowercase();
        if let Some(wrong) = file.robots.iter().find(|one| !is_small(&one.part)) {
            let message = format!("`{}` must have three small letters or more", wrong.part);
            return Err(Unread(message));
        }
        let robots = file.robots.into_iter().map(|one| (one.part, one.unless));
        Ok(Self(robots.collect()))
    }

    /// The JSON Schema of the file.
    #[must_use]
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(RobotFile)
    }

    /// Whether a program that calls itself this opens pages by itself. One without a name does.
    #[must_use]
    pub fn has(&self, name: &str) -> bool {
        let name = name.trim().to_ascii_lowercase();
        let is_one = |(part, unless): &(String, Vec<String>)| {
            name.contains(part) && !unless.iter().any(|other| name.contains(other))
        };
        name.is_empty() || self.0.iter().any(is_one)
    }
}
