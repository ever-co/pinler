// SPDX-License-Identifier: Apache-2.0
//! What a project knows about a person, beside their address.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::check::Wrong;

/// How many fields of its own a project has.
pub const MAX_CUSTOM: usize = 50;

pub(crate) const NAME_LENGTH: usize = 200;
const PHONE_LENGTH: usize = 40;
const LOCALE_LENGTH: usize = 35;
const TIME_ZONE_LENGTH: usize = 64;
const NOTE_LENGTH: usize = 5_000;
const CUSTOM_NAME_LENGTH: usize = 60;
const CUSTOM_LENGTH: usize = 500;

/// Details of a person. As an input, a member that is left out changes nothing and an empty text clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Profile {
    /// The first name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_name: Option<String>,
    /// The last name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_name: Option<String>,
    /// Where they work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub company: Option<String>,
    /// A phone number, as written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub phone: Option<String>,
    /// The country they live in, as two capital letters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    /// The language they read, for example `en` or `pt-BR`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locale: Option<String>,
    /// The time zone they live in, by the name of the IANA list, for example `Europe/Berlin`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_zone: Option<String>,
    /// What somebody wrote down about them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The fields the project has of its own, at most [`MAX_CUSTOM`].
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub custom: BTreeMap<String, String>,
}

impl Profile {
    /// First and last name as one, or nothing when neither is known.
    #[must_use]
    pub fn name(&self) -> Option<String> {
        let parts = [&self.first_name, &self.last_name].into_iter().flatten();
        let name = parts.map(String::as_str).collect::<Vec<&str>>().join(" ");
        (!name.is_empty()).then_some(name)
    }

    /// Every text a person or a page could have put an address into.
    pub fn texts(&self) -> impl Iterator<Item = &str> {
        let own = [
            &self.first_name,
            &self.last_name,
            &self.company,
            &self.phone,
            &self.locale,
            &self.time_zone,
            &self.note,
        ];
        let own = own.into_iter().flatten().map(String::as_str);
        own.chain(self.custom.values().map(String::as_str))
    }

    /// The members that hold one text each, in the order of the type.
    pub(crate) const fn single(&mut self) -> [&mut Option<String>; 8] {
        [
            &mut self.first_name,
            &mut self.last_name,
            &mut self.company,
            &mut self.phone,
            &mut self.country,
            &mut self.locale,
            &mut self.time_zone,
            &mut self.note,
        ]
    }

    /// The details without spaces around them, and what is wrong with them.
    pub(crate) fn check(&self, wrong: &mut Wrong) -> Self {
        let mut text = |name: &str, value: &Option<String>, most: usize| {
            let value = value.as_deref()?.trim();
            wrong.length(&format!("profile.{name}"), value, most);
            Some(value.to_owned())
        };
        let mut checked = Self {
            first_name: text("first_name", &self.first_name, NAME_LENGTH),
            last_name: text("last_name", &self.last_name, NAME_LENGTH),
            company: text("company", &self.company, NAME_LENGTH),
            phone: text("phone", &self.phone, PHONE_LENGTH),
            country: text("country", &self.country, NAME_LENGTH),
            locale: text("locale", &self.locale, LOCALE_LENGTH),
            time_zone: text("time_zone", &self.time_zone, TIME_ZONE_LENGTH),
            note: text("note", &self.note, NOTE_LENGTH),
            custom: BTreeMap::new(),
        };
        let is_wrong = |value: &Option<String>, is_right: fn(&str) -> bool| {
            let given = value.as_deref().filter(|one| !one.is_empty());
            given.is_some_and(|one| !is_right(one))
        };
        if is_wrong(&checked.country, is_country) {
            wrong.add(
                "profile.country",
                "must be a country as two capital letters, such as DE",
            );
        }
        if is_wrong(&checked.locale, is_locale) {
            wrong.add("profile.locale", "must be a language, such as de or pt-BR");
        }
        if is_wrong(&checked.time_zone, is_time_zone) {
            wrong.add(
                "profile.time_zone",
                "must be a time zone, such as Europe/Berlin",
            );
        }
        checked.custom = self.check_custom(wrong);
        checked
    }

    /// Without the texts that are empty, for a person who has nothing yet to clear.
    pub(crate) fn drop_empty(&mut self) {
        for value in self.single() {
            if value.as_deref() == Some("") {
                *value = None;
            }
        }
        self.custom.retain(|_, value| !value.is_empty());
    }

    fn check_custom(&self, wrong: &mut Wrong) -> BTreeMap<String, String> {
        if self.custom.len() > MAX_CUSTOM {
            wrong.add(
                "profile.custom",
                format!("may hold at most {MAX_CUSTOM} fields"),
            );
        }
        let mut checked = BTreeMap::new();
        for (name, value) in &self.custom {
            let path = format!("profile.custom.{name}");
            let value = value.trim();
            if !is_custom_name(name) {
                wrong.add(
                    "profile.custom",
                    "must have names of small letters, digits and _",
                );
            }
            wrong.length(&path, value, CUSTOM_LENGTH);
            checked.insert(name.clone(), value.to_owned());
        }
        checked
    }
}

fn is_country(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_uppercase())
}

fn is_locale(text: &str) -> bool {
    let mut parts = text.split('-');
    let language = parts.next().unwrap_or_default();
    let is_language =
        matches!(language.len(), 2 | 3) && language.bytes().all(|byte| byte.is_ascii_lowercase());
    let is_part = |part: &str| {
        (2..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
    };
    is_language && parts.all(is_part)
}

/// Whether a text has the form of such a name. Which names there are changes, and whoever counts with one knows it.
fn is_time_zone(text: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+');
    let is_part = |part: &str| !part.is_empty() && part.bytes().all(is_letter);
    text == "UTC" || (text.contains('/') && text.split('/').all(is_part))
}

/// Words of small letters and digits with one `_` between them, so that such a name is also the name of a field in a rule.
fn is_custom_name(name: &str) -> bool {
    let is_letter = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let is_word = |word: &str| !word.is_empty() && word.bytes().all(is_letter);
    name.len() <= CUSTOM_NAME_LENGTH
        && name.starts_with(|first: char| first.is_ascii_lowercase())
        && name.split('_').all(is_word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(profile: &Profile) -> Vec<String> {
        let mut wrong = Wrong::default();
        profile.check(&mut wrong);
        let errors = wrong
            .or(())
            .err()
            .map_or_else(Vec::new, |problem| problem.errors);
        errors.into_iter().map(|one| one.path).collect()
    }

    /// Every member as long as it may be, plus `more` characters.
    fn at_the_edge(more: usize) -> Profile {
        let text = |most: usize| Some("ä".repeat(most + more));
        Profile {
            first_name: text(NAME_LENGTH),
            last_name: text(NAME_LENGTH),
            company: text(NAME_LENGTH),
            phone: text(PHONE_LENGTH),
            note: text(NOTE_LENGTH),
            custom: BTreeMap::from([("plan".to_owned(), "x".repeat(CUSTOM_LENGTH + more))]),
            ..Profile::default()
        }
    }

    #[test]
    fn every_length_holds_at_its_edge() {
        assert_eq!(paths(&at_the_edge(0)), [] as [String; 0]);
        let expected = [
            "profile.first_name",
            "profile.last_name",
            "profile.company",
            "profile.phone",
            "profile.note",
            "profile.custom.plan",
        ];
        assert_eq!(paths(&at_the_edge(1)), expected);
    }

    #[test]
    fn country_language_and_own_fields_have_a_form() {
        let of = |country: &str, locale: &str| Profile {
            country: Some(country.to_owned()),
            locale: Some(locale.to_owned()),
            ..Profile::default()
        };
        for (country, locale) in [
            ("DE", "de"),
            ("BR", "pt-BR"),
            ("TW", "zh-Hant-TW"),
            ("", ""),
        ] {
            assert_eq!(
                paths(&of(country, locale)),
                [] as [String; 0],
                "{country} {locale}"
            );
        }
        for (country, locale) in [("de", "DE"), ("DEU", "german"), ("D1", "de_DE")] {
            assert_eq!(
                paths(&of(country, locale)),
                ["profile.country", "profile.locale"]
            );
        }
        let fields = |count: usize| Profile {
            custom: (0..count)
                .map(|one| (format!("field_{one}"), String::new()))
                .collect(),
            ..Profile::default()
        };
        assert_eq!(paths(&fields(MAX_CUSTOM)), [] as [String; 0]);
        assert_eq!(paths(&fields(MAX_CUSTOM + 1)), ["profile.custom"]);
        for odd in ["My field", "a__b", "a_", "_a", "1a"] {
            let odd = Profile {
                custom: BTreeMap::from([(odd.to_owned(), String::new())]),
                ..Profile::default()
            };
            assert_eq!(paths(&odd), ["profile.custom"]);
        }
    }

    #[test]
    fn a_time_zone_has_the_form_of_its_list() {
        let of = |zone: &str| Profile {
            time_zone: Some(zone.to_owned()),
            ..Profile::default()
        };
        for zone in [
            "",
            "UTC",
            "Europe/Berlin",
            "America/Argentina/Ushuaia",
            "Etc/GMT+3",
        ] {
            assert_eq!(paths(&of(zone)), [] as [String; 0], "{zone}");
        }
        for zone in ["Berlin", "Europe/", "+02:00", "Europe/New York"] {
            assert_eq!(paths(&of(zone)), ["profile.time_zone"], "{zone}");
        }
    }

    #[test]
    fn a_name_is_what_is_known_of_it() {
        let mut profile = Profile {
            first_name: Some("Ines".to_owned()),
            last_name: Some("Marti".to_owned()),
            ..Profile::default()
        };
        assert_eq!(profile.name().as_deref(), Some("Ines Marti"));
        profile.last_name = None;
        assert_eq!(profile.name().as_deref(), Some("Ines"));
        assert_eq!(Profile::default().name(), None);
    }
}
