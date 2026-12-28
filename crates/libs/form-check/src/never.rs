// SPDX-License-Identifier: Apache-2.0
//! What a form may not ask for, and what it asks for with care.

use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::field::{Field, FieldId, HiddenValue, InLanguages, Kind};
use crate::phrase::{Phrases, Said};
use crate::unread::{Unread, yaml};

/// Why a form may not ask for something.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// A password, or what brings one back.
    Password,
    /// The number of a payment card, or the digits that prove it.
    Card,
    /// A code that lets somebody in or confirms a payment.
    AccessCode,
    /// The number of a paper or a register that says who somebody is.
    IdentityNumber,
}

/// Why something is asked for only when it is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Care {
    /// Health.
    Health,
    /// What somebody believes.
    Belief,
    /// Where somebody or their family comes from.
    Origin,
    /// What somebody thinks about politics, or a union they are in.
    Opinion,
    /// Whom somebody loves.
    PrivateLife,
    /// Fingerprints, faces and genes.
    Body,
}

/// What a form may not ask for: the file `never-ask.yaml`.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "What a form may not ask for")]
struct NeverFile {
    /// What is refused.
    #[schemars(length(min = 1))]
    never: Vec<NeverWords>,
    /// What gets a note before a form opens.
    with_care: Vec<CareWords>,
}

/// Words that are refused, in one language and for one reason.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct NeverWords {
    /// The language of the words. They are looked for in every language of a form.
    language: Language,
    /// Why they are refused.
    reason: Reason,
    /// Words, or several words that follow each other. A star at the beginning or the end of a word stands for more letters.
    #[schemars(length(min = 1))]
    words: Vec<String>,
    /// Words that are refused when nothing else stands there: a field called "Credit card" asks for its number, and "Do you
    /// have a credit card?" does not.
    #[serde(default)]
    alone: Vec<String>,
    /// Harmless phrases with one of the words. They are taken out before anything is looked for.
    #[serde(default)]
    unless: Vec<String>,
    /// The words mean something else in other languages, so they count only in a text of their own.
    #[serde(default)]
    only_in_this_language: bool,
}

/// Words that get a note, in one language and for one reason.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CareWords {
    /// The language of the words. They count only in a text of this language.
    language: Language,
    /// Why they get a note.
    reason: Care,
    /// Words, or several words that follow each other. A star at the beginning or the end of a word stands for more letters.
    #[schemars(length(min = 1))]
    words: Vec<String>,
    /// Harmless phrases with one of the words.
    #[serde(default)]
    unless: Vec<String>,
}

/// The list of what a form may not ask for, ready to be asked.
#[derive(Debug, Clone)]
pub struct NeverAsk {
    never: Vec<Entry<Reason>>,
    with_care: Vec<Entry<Care>>,
    harmless: Phrases,
}

#[derive(Debug, Clone)]
struct Entry<R> {
    /// The one language it counts in. Nothing: in every one.
    only_in: Option<Language>,
    reason: R,
    words: Phrases,
    alone: Phrases,
    /// Only for this entry.
    harmless: Phrases,
}

impl<R> Entry<R> {
    fn is_in(&self, said: &Said) -> bool {
        said.has(&self.words) || said.is_one_of(&self.alone)
    }
}

impl NeverAsk {
    /// The list of a file.
    pub fn read(text: &str) -> Result<Self, Unread> {
        let file: NeverFile = yaml(text)?;
        let harmless: Vec<&String> = file.never.iter().flat_map(|one| &one.unless).collect();
        let harmless = Phrases::read(&harmless).map_err(Unread)?;
        let none = Phrases::read::<&str>(&[]).map_err(Unread)?;
        let never = file.never.into_iter().map(|one| {
            Ok(Entry {
                only_in: one.only_in_this_language.then_some(one.language),
                reason: one.reason,
                words: Phrases::read(&one.words).map_err(Unread)?,
                alone: Phrases::read(&one.alone).map_err(Unread)?,
                harmless: none.clone(),
            })
        });
        let with_care = file.with_care.into_iter().map(|one| {
            Ok(Entry {
                only_in: Some(one.language),
                reason: one.reason,
                words: Phrases::read(&one.words).map_err(Unread)?,
                alone: none.clone(),
                harmless: Phrases::read(&one.unless).map_err(Unread)?,
            })
        });
        Ok(Self {
            never: never.collect::<Result<_, Unread>>()?,
            with_care: with_care.collect::<Result<_, Unread>>()?,
            harmless,
        })
    }

    /// The JSON Schema of the file.
    #[must_use]
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(NeverFile)
    }

    /// Why a text of this language is refused beside a field, if it is.
    #[must_use]
    pub fn refuses(&self, text: &str, language: &Language) -> Option<Reason> {
        let said = Said::read(text).without(&self.harmless);
        first_in(&self.never, &said, language)
    }

    /// Why a text of this language gets a note, if it does.
    #[must_use]
    pub fn careful(&self, text: &str, language: &Language) -> Option<Care> {
        first_in(&self.with_care, &Said::read(text), language)
    }

    /// The first field that asks for what no form asks for. Its label, its help and the name in the address of a hidden value
    /// are read.
    #[must_use]
    pub fn first_refused(&self, fields: &[Field]) -> Option<(FieldId, Reason)> {
        let refused = |field: &Field| {
            let words = in_each(field, |text, language| self.refuses(text, language));
            words.or_else(|| self.refused_name(field))
        };
        fields
            .iter()
            .find_map(|field| Some((field.id.clone(), refused(field)?)))
    }

    /// The fields that ask for something the law protects more.
    #[must_use]
    pub fn asked_with_care(&self, fields: &[Field]) -> Vec<(FieldId, Care)> {
        let care = |field: &Field| in_each(field, |text, language| self.careful(text, language));
        let found = fields
            .iter()
            .map(|field| Some((field.id.clone(), care(field)?)));
        found.flatten().collect()
    }

    /// `?password=` and `?pin_code=` carry what no form asks for, whatever the label says.
    fn refused_name(&self, field: &Field) -> Option<Reason> {
        let Kind::Hidden {
            value: HiddenValue::FromAddress(name),
        } = &field.kind
        else {
            return None;
        };
        let words = name.as_str().replace(['_', '-', '.'], " ");
        let said = Said::read(&words).without(&self.harmless);
        let found = self.never.iter().find(|entry| entry.is_in(&said))?;
        Some(found.reason)
    }
}

fn in_each<R>(field: &Field, read: impl Fn(&str, &Language) -> Option<R>) -> Option<R> {
    let in_all = |words: &InLanguages| {
        words
            .iter()
            .find_map(|(language, text)| read(text, language))
    };
    in_all(&field.label).or_else(|| in_all(&field.help))
}

fn first_in<R: Copy>(entries: &[Entry<R>], said: &Said, language: &Language) -> Option<R> {
    let counts = |entry: &&Entry<R>| {
        let only_in = entry.only_in.as_ref();
        only_in.is_none_or(|own| base(own) == base(language))
    };
    let mut entries = entries.iter().filter(counts);
    let found = entries.find(|entry| entry.is_in(&said.without(&entry.harmless)))?;
    Some(found.reason)
}

/// `pt-BR` reads the words of `pt`.
fn base(language: &Language) -> &str {
    language.as_str().split('-').next().unwrap_or_default()
}
