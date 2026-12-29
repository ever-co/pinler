// SPDX-License-Identifier: Apache-2.0
//! What somebody says about a site before there is a project for it.

use std::ops::RangeInclusive;

use ever_pinler_core::problem::{FieldProblem, Problem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::host_name::is_host_name;

/// The market of a project when nobody names one.
pub const DEFAULT_MARKET: &str = "US";

/// The language of a project when nobody names one.
pub const DEFAULT_LANGUAGE: &str = "en";

const NAME_LENGTH: RangeInclusive<usize> = 1..=160;
const DOMAIN_LENGTH: RangeInclusive<usize> = 3..=253;

/// A project somebody wants to make.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct NewProject {
    /// What people call it: 1 to 160 characters.
    pub name: String,
    /// The host name of the site.
    pub domain: String,
    /// Two capital letters, [`DEFAULT_MARKET`] when absent.
    #[serde(default)]
    pub market: Option<String>,
    /// A language, with its country or without, [`DEFAULT_LANGUAGE`] when absent.
    #[serde(default)]
    pub language: Option<String>,
}

/// The details of a project that keep its rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectDetails {
    /// What people call it.
    pub name: String,
    /// The host name of the site, in lower case.
    pub domain: String,
    /// The country it is measured in.
    pub market: String,
    /// The language it is measured in.
    pub language: String,
}

/// The name of a project as it is stored, or what is wrong with it.
pub fn project_name(name: &str) -> Result<String, Problem> {
    let name = name.trim_matches(is_space).to_owned();
    let mut wrong = Wrong::default();
    wrong.unless_length("name", &name, &NAME_LENGTH);
    wrong.or(name)
}

impl NewProject {
    /// The details as they are stored, or everything that is wrong with them. Whoever implements
    /// [`Projects`](crate::Projects) asks this before anything else.
    pub fn check(self) -> Result<ProjectDetails, Problem> {
        let details = ProjectDetails {
            name: self.name.trim_matches(is_space).to_owned(),
            domain: self.domain.trim_matches(is_space).to_lowercase(),
            market: self.market.unwrap_or_else(|| DEFAULT_MARKET.to_owned()),
            language: self.language.unwrap_or_else(|| DEFAULT_LANGUAGE.to_owned()),
        };
        let mut wrong = Wrong::default();
        wrong.unless_length("name", &details.name, &NAME_LENGTH);
        wrong.unless_length("domain", &details.domain, &DOMAIN_LENGTH);
        if !is_host_name(&details.domain) {
            wrong.add("domain", "must be a valid domain name");
        }
        if !is_market(&details.market) {
            wrong.add("market", "must match /^[A-Z]{2}$/ regular expression");
        }
        if !is_language(&details.language) {
            let rule = "must match /^[a-z]{2,3}(-[A-Z]{2})?$/ regular expression";
            wrong.add("language", rule);
        }
        wrong.or(details)
    }
}

/// What is wrong so far.
#[derive(Default)]
struct Wrong(Vec<FieldProblem>);

impl Wrong {
    fn add(&mut self, member: &str, rule: &str) {
        self.0.push(FieldProblem {
            path: member.to_owned(),
            message: format!("{member} {rule}"),
        });
    }

    fn unless_length(&mut self, member: &str, text: &str, length: &RangeInclusive<usize>) {
        let (least, most) = (length.start(), length.end());
        let count = text.chars().count();
        if count < *least {
            let rule = format!("must be longer than or equal to {least} characters");
            self.add(member, &rule);
        }
        if count > *most {
            let rule = format!("must be shorter than or equal to {most} characters");
            self.add(member, &rule);
        }
    }

    fn or<T>(self, value: T) -> Result<T, Problem> {
        if self.0.is_empty() {
            return Ok(value);
        }
        let sentences: Vec<&str> = self.0.iter().map(|one| one.message.as_str()).collect();
        Err(Problem::invalid(sentences.join(", "), self.0))
    }
}

/// What the old product took away around a text. Rust also counts U+0085 as a space, and does not count the mark some
/// editors write at the start of a text.
fn is_space(one: char) -> bool {
    match one {
        '\u{85}' => false,
        '\u{feff}' => true,
        _ => one.is_whitespace(),
    }
}

fn is_market(text: &str) -> bool {
    text.len() == 2 && text.bytes().all(|byte| byte.is_ascii_uppercase())
}

fn is_language(text: &str) -> bool {
    let (language, country) = match text.split_once('-') {
        Some((language, country)) => (language, Some(country)),
        None => (text, None),
    };
    let is_code = matches!(language.len(), 2 | 3);
    let is_lower = language.bytes().all(|byte| byte.is_ascii_lowercase());
    is_code && is_lower && country.is_none_or(is_market)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(domain: &str) -> NewProject {
        NewProject {
            name: "Acme".to_owned(),
            domain: domain.to_owned(),
            ..NewProject::default()
        }
    }

    fn sentences(project: NewProject) -> Vec<String> {
        let problem = project.check().expect_err("something is wrong");
        assert_eq!(
            (problem.status, problem.code.as_ref()),
            (400, "validation_failed")
        );
        let errors = problem.errors.into_iter();
        errors.map(|one| one.message).collect()
    }

    #[test]
    fn spaces_and_capital_letters_do_not_matter() {
        let project = NewProject {
            name: " \u{feff}Acme Shop\n".to_owned(),
            domain: " Shop.Example.COM ".to_owned(),
            market: Some("DE".to_owned()),
            language: Some("pt-BR".to_owned()),
        };
        let details = project.check().expect("a project");
        assert_eq!(details.name, "Acme Shop");
        assert_eq!(details.domain, "shop.example.com");
        assert_eq!(
            (details.market.as_str(), details.language.as_str()),
            ("DE", "pt-BR")
        );
    }

    #[test]
    fn what_the_old_product_kept_around_a_name_stays() {
        let project = NewProject {
            name: "\u{85}Acme\u{85}".to_owned(),
            ..site("example.com")
        };
        let details = project.check().expect("a project");
        assert_eq!(details.name, "\u{85}Acme\u{85}");
    }

    #[test]
    fn a_project_is_for_the_united_states_in_english_unless_somebody_says_more() {
        let details = site("example.com").check().expect("a project");
        assert_eq!(
            (details.market.as_str(), details.language.as_str()),
            ("US", "en")
        );
    }

    #[test]
    fn a_site_is_named_by_its_host_alone() {
        for address in ["https://example.com", "example.com/page", "example.com:443"] {
            let said = sentences(site(address));
            assert_eq!(said, ["domain must be a valid domain name"], "{address}");
        }
    }

    #[test]
    fn everything_that_is_wrong_is_said_at_once() {
        let project = NewProject {
            name: "  ".to_owned(),
            domain: "a".to_owned(),
            market: Some("us".to_owned()),
            language: Some("english".to_owned()),
        };
        let expected = [
            "name must be longer than or equal to 1 characters",
            "domain must be longer than or equal to 3 characters",
            "domain must be a valid domain name",
            "market must match /^[A-Z]{2}$/ regular expression",
            "language must match /^[a-z]{2,3}(-[A-Z]{2})?$/ regular expression",
        ];
        assert_eq!(sentences(project), expected);
    }

    #[test]
    fn a_name_has_at_most_160_characters() {
        let named = |count| NewProject {
            name: "ä".repeat(count),
            ..site("example.com")
        };
        assert!(named(160).check().is_ok());
        let said = sentences(named(161));
        assert_eq!(
            said,
            ["name must be shorter than or equal to 160 characters"]
        );
    }

    #[test]
    fn a_language_is_a_code_with_or_without_a_country() {
        for language in ["en", "fil", "pt-BR"] {
            assert!(is_language(language), "{language}");
        }
        for language in ["", "e", "EN", "en-", "en-us", "en-USA", "abcd", "en_US"] {
            assert!(!is_language(language), "{language}");
        }
    }
}
