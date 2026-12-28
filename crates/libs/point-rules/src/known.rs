// SPDX-License-Identifier: Apache-2.0
//! What is known of a person or of a company.

use std::collections::BTreeMap;
use std::fmt;

use serde::Deserialize;
use time::Date;

/// All that the rules can ask about one person or one company.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Known {
    /// What happened.
    pub did: Vec<Happening>,
    /// Facts about a company.
    pub facts: Vec<Fact>,
    /// The last day on which each of its people did something with us.
    pub active: Vec<Date>,
}

/// Something that happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Happening {
    /// The id of its declaration, such as `forms.filled-in`.
    pub did: String,
    /// Its settings, such as which form.
    pub with: BTreeMap<String, String>,
    /// The day in UTC.
    pub on: Date,
    /// How often on this day.
    pub times: u32,
}

/// A fact about a company.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    /// Its name, such as `employees`.
    pub fact: String,
    /// What it says.
    pub value: FactValue,
    /// The day from which it is known. Without one it counts nothing.
    pub on: Option<Date>,
    /// Whether somebody can look it up. Without a source it counts nothing.
    pub has_source: bool,
}

/// What a fact says.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum FactValue {
    /// A number, such as how many people work there.
    Number(f64),
    /// A word, such as a country.
    Text(String),
}

impl fmt::Display for FactValue {
    fn fmt(&self, text: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(number) => write!(text, "{number}"),
            Self::Text(word) => text.write_str(word),
        }
    }
}
