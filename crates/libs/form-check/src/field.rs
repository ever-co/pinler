// SPDX-License-Identifier: Apache-2.0
//! What a form asks.

use std::collections::BTreeMap;

use ever_pinler_core::language::Language;
use ever_pinler_subscribers_api::{AudienceId, ConsentTextId};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

use crate::amount::Amount;

time::serde::format_description!(day_form, Date, "[year]-[month]-[day]");

/// The same words in each language of a form.
pub type InLanguages = BTreeMap<Language, String>;

macro_rules! names {
    ($($(#[$doc:meta])* $name:ident, $pattern:literal, $sentence:literal, $is:expr;)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
        #[serde(try_from = "String", into = "String")]
        #[schemars(extend("pattern" = $pattern))]
        pub struct $name(String);

        impl $name {
            /// Reads one, or says what it must be.
            pub fn parse(text: impl Into<String>) -> Result<Self, &'static str> {
                let text = text.into();
                let is_name: fn(&str) -> bool = $is;
                is_name(&text).then_some(Self(text)).ok_or($sentence)
            }

            /// The name as it is written.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl TryFrom<String> for $name {
            type Error = &'static str;

            fn try_from(text: String) -> Result<Self, &'static str> {
                Self::parse(text)
            }
        }

        impl From<$name> for String {
            fn from(name: $name) -> Self {
                name.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl std::borrow::Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }
    )*};
}

names! {
    /// The name of a field in its form. It stays the same when the label changes.
    FieldId, "^[a-z][a-z0-9]*(-[a-z0-9]+)*$",
    "must be small letters, digits and hyphens, at most 40, and begin with a letter",
    |text| text.starts_with(|first: char| first.is_ascii_lowercase()) && is_name(text);
    /// The name of a choice in its field.
    ChoiceId, "^[a-z0-9]+(-[a-z0-9]+)*$",
    "must be small letters, digits and hyphens, at most 40",
    is_name;
    /// A name in the query of an address, such as `plan` in `?plan=pro`.
    AddressName, "^[A-Za-z0-9_.-]{1,60}$",
    "must be 1 to 60 letters, digits, dots, hyphens and underscores",
    |text| (1..=60).contains(&text.len()) && text.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(&byte));
}

fn is_name(text: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let is_word = |word: &str| !word.is_empty() && word.bytes().all(is_letter);
    text.len() <= 40 && text.split('-').all(is_word)
}

/// One field of a form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Field {
    /// Its name in the form.
    pub id: FieldId,
    /// What it asks for.
    #[serde(flatten)]
    pub kind: Kind,
    /// What stands above it and is always visible. A hidden value has none.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub label: InLanguages,
    /// A line of help below the label.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub help: InLanguages,
    /// Whether nobody can leave it empty.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needed: bool,
    /// When it shows. Left out: always.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_when: Option<ShowWhen>,
    /// Where the value goes beside the answer.
    #[serde(default, skip_serializing_if = "GoesTo::is_the_answer")]
    pub goes_to: GoesTo,
}

/// What a field asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum Kind {
    /// The whole name in one.
    Name,
    /// The first name.
    FirstName,
    /// The last name.
    LastName,
    /// The e-mail address.
    Email,
    /// The company.
    Company,
    /// A number of a telephone.
    Phone,
    /// A country out of the list.
    Country,
    /// The address of a site.
    WebAddress,
    /// One line.
    ShortText,
    /// Several lines.
    LongText,
    /// A number.
    Number {
        /// The lowest one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        least: Option<Amount>,
        /// The highest one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<Amount>,
    },
    /// A day.
    Day {
        /// The first one.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "day_form::option"
        )]
        #[schemars(with = "Option<String>", extend("format" = "date"))]
        from: Option<Date>,
        /// The last one.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            with = "day_form::option"
        )]
        #[schemars(with = "Option<String>", extend("format" = "date"))]
        until: Option<Date>,
    },
    /// One out of several choices.
    ChooseOne {
        /// The choices in their order.
        choices: Vec<Choice>,
    },
    /// Any number of several choices.
    ChooseSeveral {
        /// The choices in their order.
        choices: Vec<Choice>,
        /// How many somebody can take. Left out: all.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_most: Option<u8>,
    },
    /// A tick.
    YesNo,
    /// A tick that lets somebody join an audience. It has no label of its own: beside it stands the text of the audience
    /// that a person approved.
    News {
        /// The audience.
        audience: AudienceId,
        /// The approved texts as they stood when the form was frozen. A draft has none.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        texts: BTreeMap<Language, AgreedText>,
    },
    /// A value nobody sees and nobody types.
    Hidden {
        /// Where it comes from.
        value: HiddenValue,
    },
}

/// The words somebody agrees to with a tick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgreedText {
    /// Which text of the audience it is.
    pub id: ConsentTextId,
    /// The words.
    pub text: String,
}

/// A choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Choice {
    /// Its name in the field.
    pub id: ChoiceId,
    /// What stands beside it.
    pub label: InLanguages,
    /// The tag a person gets who takes it, when the field gives tags. Left out: its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

/// Where a hidden value comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum HiddenValue {
    /// It is always this text. Whoever sends another one is refused.
    Fixed(String),
    /// It stands in the address of the page under this name.
    FromAddress(AddressName),
}

/// When a field shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ShowWhen {
    /// A field before it, with choices or a tick.
    pub field: FieldId,
    /// The choice that has to be taken. Left out for a tick, which has to be set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub choice: Option<ChoiceId>,
}

/// Where a value goes beside the answer. The name, the address, the company, the telephone, the country and the site go to
/// the person by themselves.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum GoesTo {
    /// Nowhere else.
    #[default]
    Answer,
    /// To this field the project has of its own.
    OwnField(String),
    /// Each choice that is taken is a tag of the person.
    Tags,
}

impl GoesTo {
    /// Whether it stays in the answer.
    #[must_use]
    pub fn is_the_answer(&self) -> bool {
        *self == Self::Answer
    }
}

impl Kind {
    /// Whether it says something about who somebody is. A form has each of these once.
    #[must_use]
    pub const fn is_about_the_person(&self) -> bool {
        matches!(
            self,
            Self::Name
                | Self::FirstName
                | Self::LastName
                | Self::Email
                | Self::Company
                | Self::Phone
                | Self::Country
                | Self::WebAddress
        )
    }

    /// The choices, for a field that has some.
    #[must_use]
    pub fn choices(&self) -> &[Choice] {
        match self {
            Self::ChooseOne { choices } | Self::ChooseSeveral { choices, .. } => choices,
            _ => &[],
        }
    }

    /// The audience somebody joins with it.
    #[must_use]
    pub const fn audience(&self) -> Option<AudienceId> {
        match self {
            Self::News { audience, .. } => Some(*audience),
            _ => None,
        }
    }
}

impl Field {
    /// Its label in this language, or in the first one that has it. Beside news it is the text people agree to.
    #[must_use]
    pub fn label_in(&self, language: &Language) -> &str {
        let Kind::News { texts, .. } = &self.kind else {
            return in_language(&self.label, language);
        };
        let found = texts.get(language).or_else(|| texts.values().next());
        found.map_or("", |one| one.text.as_str())
    }

    /// Its line of help in this language. Nothing when there is none.
    #[must_use]
    pub fn help_in(&self, language: &Language) -> Option<&str> {
        let help = in_language(&self.help, language);
        (!help.is_empty()).then_some(help)
    }
}

impl Choice {
    /// Its label in this language, or in the first one that has it.
    #[must_use]
    pub fn label_in(&self, language: &Language) -> &str {
        in_language(&self.label, language)
    }
}

fn in_language<'a>(words: &'a InLanguages, language: &Language) -> &'a str {
    let found = words.get(language).or_else(|| words.values().next());
    found.map_or_default(String::as_str)
}
