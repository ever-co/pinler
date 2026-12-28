// SPDX-License-Identifier: Apache-2.0
//! What can never stand in a rule.

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{About, Refused, Rules, When, Wrong};

/// The list of what can never stand in a rule, such as a birthday.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Never {
    /// Each with small letters and hyphens. `first-name` also refuses `person.first-name` and `first-name-2`, and never
    /// `form-name`.
    #[schemars(length(min = 1))]
    pub names: Vec<String>,
}

impl Never {
    /// The list of a file.
    pub fn read(yaml: &str) -> Result<Self, Refused> {
        let unread = |why: String| Refused {
            rule: None,
            what: Wrong::Unread(why),
        };
        let never: Self = serde_saphyr::from_str(yaml).map_err(|why| unread(why.to_string()))?;
        if never.names.iter().any(|name| words_of(name) == "--") {
            return Err(unread("a name is empty".to_owned()));
        }
        Ok(never)
    }

    /// The name of the list that this id of a declaration, or name of a setting, holds.
    #[must_use]
    pub fn refuses(&self, name: &str) -> Option<&str> {
        let name = words_of(name);
        let mut names = self.names.iter().map(String::as_str);
        names.find(|never| name.contains(&words_of(never)))
    }

    /// Refuses rules about people that ask for something on the list. A company has a country, and a person has none here.
    pub fn check(&self, rules: &Rules) -> Result<(), Refused> {
        if rules.about == About::Companies {
            return Ok(());
        }
        for (place, rule) in rules.rules.iter().enumerate() {
            let mut names = match &rule.when {
                When::Did {
                    did,
                    with,
                    without,
                    once_for,
                    ..
                } => {
                    let settings = with.keys().chain(without.keys()).chain(once_for);
                    settings.chain([did]).collect()
                }
                When::Fact { fact, .. } => vec![fact],
                When::ActivePeople { .. } => Vec::new(),
            };
            names.sort();
            if let Some(never) = names.iter().find_map(|name| self.refuses(name)) {
                return Err(Refused {
                    rule: Some(place),
                    what: Wrong::Never(never.to_owned()),
                });
            }
        }
        Ok(())
    }
}

/// `person.firstName` as `-person-first-name-`.
fn words_of(name: &str) -> String {
    let mut words = String::from("-");
    for sign in name.chars() {
        if sign.is_uppercase() && !words.ends_with('-') {
            words.push('-');
        }
        if sign.is_alphanumeric() {
            words.extend(sign.to_lowercase());
        } else if !words.ends_with('-') {
            words.push('-');
        }
    }
    if words.len() == 1 || !words.ends_with('-') {
        words.push('-');
    }
    words
}
