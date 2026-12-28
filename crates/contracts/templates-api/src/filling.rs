// SPDX-License-Identifier: Apache-2.0
//! What one person gets into a text.

use std::collections::BTreeMap;

use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::{Wrong, length};
use crate::field::{FieldName, WAY_OUT};
use crate::line::{NO_LINK, is_link};

/// How many values and links one filling holds at most.
pub const MAX_VALUES: usize = 200;

/// The longest value, in characters.
pub const VALUE_LENGTH: usize = 5_000;

/// The value of a field.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum FieldValue {
    /// Yes or no, for a condition.
    YesNo(bool),
    /// Words. They arrive as they are and never become markup. An empty text says that nobody knows it.
    Text(String),
}

/// A link that comes with a filling.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct GivenLink {
    /// The address, `https` or `mailto`.
    pub address: String,
    /// Whether whoever holds it acts as this person: confirms, or signs in. Such a link is never counted.
    #[serde(default)]
    pub lets_in: bool,
}

/// Everything one person gets into a text. The caller gives every value. `templates` asks nobody for one, and adds only
/// what the brand kit of the project says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Filling {
    /// Who. Left out for a text that belongs to nobody, such as an example.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<ContactId>,
    /// The language they read. The nearest approved one is taken: `de-AT`, else `de`, else the main one of the template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<Language>,
    /// The values, each by the name of its field. One that is not named is not known.
    #[serde(default)]
    pub values: BTreeMap<FieldName, FieldValue>,
    /// The links the text asks for by a name, such as `links.confirm`. The way out is none of them: whoever sends fills it
    /// in.
    #[serde(default)]
    pub links: BTreeMap<FieldName, GivenLink>,
}

impl Filling {
    pub(crate) fn check(&self, path: &str, wrong: &mut Wrong) {
        if self.values.len() + self.links.len() > MAX_VALUES {
            wrong.add(path, format!("must be at most {MAX_VALUES} values"));
        }
        for (field, value) in &self.values {
            let FieldValue::Text(text) = value else {
                continue;
            };
            wrong.count(
                &format!("{path}.values.{field}"),
                length(text),
                VALUE_LENGTH,
            );
        }
        for (field, link) in &self.links {
            let path = format!("{path}.links.{field}");
            if field.as_str() == WAY_OUT {
                wrong.add(&path, "must be left to whoever sends");
            } else if !is_link(&link.address) {
                wrong.add(&path, NO_LINK);
            }
        }
    }
}
