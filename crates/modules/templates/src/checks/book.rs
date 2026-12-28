// SPDX-License-Identifier: Apache-2.0
//! The rules and the words they look for, as the files in `data` say them. Every number and every sentence stands there,
//! so a correction needs no change of the program.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use ever_pinler_db::DbErr;
use serde::Deserialize;
use time::Date;
use time::format_description::well_known::Iso8601;

use super::rules::{About, purpose};

const RULES: &str = include_str!("../../data/checks.yaml");
const WORDS: [&str; 2] = [
    include_str!("../../data/words.en.yaml"),
    include_str!("../../data/words.de.yaml"),
];

static BUILT_IN: LazyLock<Result<Book, String>> = LazyLock::new(|| Book::read(RULES, &WORDS));

/// A rule.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rule {
    pub(super) holds: bool,
    pub(super) says: String,
    /// What it says of a link that is no button.
    #[serde(default)]
    pub(super) of_a_link: Option<String>,
    /// What it says for a reason that has a sentence of its own.
    #[serde(default)]
    pub(super) because: BTreeMap<String, String>,
    /// What it says before that when redirects led there.
    #[serde(default)]
    pub(super) after_redirects: Option<String>,
    /// What it says when there is one of something.
    #[serde(default)]
    pub(super) one: Option<String>,
    /// What it adds when there is something nearly right.
    #[serde(default)]
    pub(super) nearest: Option<String>,
    #[serde(default)]
    pub(super) most: Option<usize>,
    #[serde(default)]
    pub(super) fewest: Option<f64>,
    /// How many letters a word has at least that counts.
    #[serde(default)]
    pub(super) letters: Option<usize>,
    /// What is looked for in every language.
    #[serde(default)]
    pub(super) everywhere: Vec<String>,
    /// How many words a text has at least that is measured.
    #[serde(default)]
    pub(super) words: Option<usize>,
    /// The purposes it is for. All when left out.
    #[serde(default)]
    pub(super) only_for: Option<Vec<String>>,
    /// The languages it is for. All when left out.
    #[serde(default)]
    pub(super) only_in: Option<Vec<String>>,
    #[serde(default)]
    pub(super) not_measured: Option<String>,
    #[serde(default, rename = "source")]
    _source: Option<String>,
    #[serde(default, rename = "read_on")]
    _read_on: Option<String>,
}

/// The words of a language.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Words {
    language: String,
    #[serde(default)]
    spam: Option<Spam>,
    pub(super) left_over: LeftOver,
    pub(super) short_forms: Vec<String>,
    pub(super) we: Vec<String>,
    pub(super) you: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct Spam {
    words: BTreeMap<String, String>,
}

/// What somebody forgot to fill in.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct LeftOver {
    pub(super) texts: Vec<String>,
    pub(super) in_brackets: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct File {
    dated: String,
    checks: BTreeMap<String, Rule>,
}

/// All rules with their words.
#[derive(Debug, Clone)]
pub(crate) struct Book {
    /// The day the rules are of.
    pub(crate) dated: Date,
    rules: BTreeMap<String, Rule>,
    words: BTreeMap<String, Words>,
}

impl Book {
    /// The rules this program comes with.
    pub(crate) fn built_in() -> Result<&'static Self, DbErr> {
        BUILT_IN
            .as_ref()
            .map_err(|problem| DbErr::Custom(problem.clone()))
    }

    /// The rules of these files, or what is wrong with one.
    pub(crate) fn read(rules: &str, words: &[&str]) -> Result<Self, String> {
        let file: File = serde_saphyr::from_str(rules).map_err(|error| error.to_string())?;
        let dated = Date::parse(&file.dated, &Iso8601::DATE).map_err(|error| error.to_string())?;
        let mut of_languages = BTreeMap::new();
        for words in words {
            let words: Words = serde_saphyr::from_str(words).map_err(|error| error.to_string())?;
            of_languages.insert(words.language.clone(), words);
        }
        Ok(Self {
            dated,
            rules: file.checks,
            words: of_languages,
        })
    }

    /// The rule of this name, when it counts for such a text.
    pub(super) fn rule(&self, name: &str, about: &About<'_>) -> Option<&Rule> {
        let is_for = |only: &Option<Vec<String>>, value: &str| {
            only.as_ref()
                .is_none_or(|only| only.iter().any(|one| one == value))
        };
        let rule = self.rules.get(name)?;
        let counts = is_for(&rule.only_for, purpose(about.purpose))
            && is_for(&rule.only_in, about.main_language());
        counts.then_some(rule)
    }

    /// The words of a language. `de-AT` reads those of `de`.
    pub(super) fn words(&self, language: &str) -> Option<&Words> {
        self.words.get(language)
    }

    /// What a rule says where it cannot measure.
    pub(super) fn not_measured(&self, name: &str) -> Option<&str> {
        self.rules.get(name)?.not_measured.as_deref()
    }

    #[cfg(test)]
    pub(super) fn names(&self) -> impl Iterator<Item = &str> {
        self.rules.keys().map(String::as_str)
    }
}

impl Words {
    /// The phrases a filter for spam looks for.
    pub(super) fn spam(&self) -> impl Iterator<Item = &str> {
        self.spam
            .iter()
            .flat_map(|spam| spam.words.keys().map(String::as_str))
    }
}
