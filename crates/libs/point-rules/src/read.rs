// SPDX-License-Identifier: Apache-2.0
//! The file of a score, and what is refused in it.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::Deserialize;

use crate::{About, HalfIn, MOST_POINTS, MOST_RULES, Rule, Rules, Test, When};

/// A signal is about a company, so what a score about companies hears begins with this.
const SIGNALS: &str = "signals.";

/// The file of a score.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "The rules of a score")]
struct ScoreFile {
    /// The name of the score: small letters and hyphens.
    #[schemars(regex(pattern = r"^[a-z][a-z0-9-]{0,59}$"))]
    score: String,
    /// What the score is about.
    about: About,
    /// The rules, in the order of the table.
    #[schemars(length(min = 1, max = 30))]
    rules: Vec<RuleFile>,
}

/// One rule. It has one of `did`, `fact` and `active_people`.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
struct RuleFile {
    /// Something that happened: the id of its declaration.
    did: Option<String>,
    /// The setting has one of these values. An empty list is "nobody has chosen yet": the rule counts nothing.
    #[serde(rename = "where")]
    with: BTreeMap<String, Vec<String>>,
    /// The setting has none of these values.
    #[serde(rename = "not_where")]
    without: BTreeMap<String, Vec<String>>,
    /// Of several with the same value of this setting only the newest counts, and once.
    once_for: Option<String>,
    /// The time in which its points become half. Every rule with `did` has one.
    half_in: Option<HalfIn>,
    /// A fact about a company: its name.
    fact: Option<String>,
    /// The number of the fact is this or more.
    from: Option<f64>,
    /// The number of the fact is this or less.
    to: Option<f64>,
    /// The fact says one of these words. An empty list is "nobody has chosen yet": the rule counts nothing.
    one_of: Option<Vec<String>>,
    /// How many people of the company did something with us in this time, such as `30 days`.
    #[schemars(regex(pattern = r"^[1-9][0-9]{0,2} days$"))]
    active_people: Option<String>,
    /// The points for each time, from -100 to 100, not 0.
    #[schemars(range(min = -100, max = 100))]
    points: i64,
    /// All lines of the rule together give at most so many points.
    #[schemars(range(min = 1))]
    at_most: Option<i64>,
}

/// Why rules are not taken, with the place of the rule, counted from 0.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{what}")]
pub struct Refused {
    /// The rule, when it is one of them.
    pub rule: Option<usize>,
    /// What is wrong.
    pub what: Wrong,
}

/// What is wrong with rules, in a sentence for the person who writes them.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Wrong {
    /// It is no file of this form.
    #[error("This is no file of a score: {0}")]
    Unread(String),
    /// The name of the score.
    #[error("The name of a score has small letters and hyphens, at most 60.")]
    Name,
    /// None, or too many.
    #[error("A score has 1 to {MOST_RULES} rules.")]
    HowMany,
    /// Too many or too few points.
    #[error("Points go from \u{2212}{MOST_POINTS} to {MOST_POINTS}.")]
    Points,
    /// 0 points.
    #[error("A rule without points says nothing.")]
    NoPoints,
    /// The most points of a rule.
    #[error("The most points of a rule are more than 0.")]
    AtMost,
    /// It never fades.
    #[error("Choose how fast it fades. What somebody did three years ago says little about today.")]
    NoFading,
    /// Two things in one rule, or none.
    #[error(
        "A rule asks for one thing: something that happened, a fact, or people who were active."
    )]
    OneThing,
    /// A word that belongs to another kind of rule.
    #[error("'{0}' does not belong to this kind of rule.")]
    NotHere(&'static str),
    /// A range that holds no number, or a fact without a test.
    #[error("Say what the fact has to be: from, to, or one of some words.")]
    Test,
    /// The time of the active people.
    #[error("The time is a number of days, 1 to 365, such as \"30 days\".")]
    Time,
    /// Something from outside in a score about people.
    #[error("A score about people counts only what they did with us.")]
    OnlyWithUs,
    /// What a person did in a score about companies.
    #[error(
        "A score about companies counts signals, facts and how many of their people were active."
    )]
    NoPersons,
    /// It can never stand in a rule.
    #[error("'{0}' can never stand in a rule.")]
    Never(String),
}

impl Rules {
    /// The rules of a file.
    pub fn read(yaml: &str) -> Result<Self, Refused> {
        let whole = |what| Refused { rule: None, what };
        let file: ScoreFile =
            serde_saphyr::from_str(yaml).map_err(|why| whole(Wrong::Unread(why.to_string())))?;
        if !is_name(&file.score) {
            return Err(whole(Wrong::Name));
        }
        if file.rules.is_empty() || file.rules.len() > MOST_RULES {
            return Err(whole(Wrong::HowMany));
        }
        let rules = file.rules.into_iter().enumerate().map(|(place, rule)| {
            rule.checked(file.about).map_err(|what| Refused {
                rule: Some(place),
                what,
            })
        });
        Ok(Self {
            score: file.score,
            about: file.about,
            rules: rules.collect::<Result<_, _>>()?,
        })
    }

    /// The JSON schema of the file, for an editor and for a program that writes one.
    #[must_use]
    pub fn schema() -> schemars::Schema {
        schemars::schema_for!(ScoreFile)
    }
}

fn is_name(name: &str) -> bool {
    let begins = name.starts_with(|sign: char| sign.is_ascii_lowercase());
    let is_sign = |sign: char| sign.is_ascii_lowercase() || sign.is_ascii_digit() || sign == '-';
    begins && name.len() <= 60 && name.chars().all(is_sign)
}

impl RuleFile {
    fn checked(self, about: About) -> Result<Rule, Wrong> {
        if self.points == 0 {
            return Err(Wrong::NoPoints);
        }
        let points = i32::try_from(self.points).map_err(|_| Wrong::Points)?;
        if points.abs() > MOST_POINTS {
            return Err(Wrong::Points);
        }
        let at_most = self.at_most.map(i32::try_from).transpose();
        let at_most = at_most.map_err(|_| Wrong::AtMost)?;
        if at_most.is_some_and(|most| most < 1) {
            return Err(Wrong::AtMost);
        }
        let when = match (&self.did, &self.fact, &self.active_people) {
            (Some(_), None, None) => self.happening(about)?,
            (None, Some(_), None) => self.fact(about)?,
            (None, None, Some(_)) => self.active_people(about)?,
            _ => return Err(Wrong::OneThing),
        };
        Ok(Rule {
            when,
            points,
            at_most,
        })
    }

    fn happening(self, about: About) -> Result<When, Wrong> {
        self.refuse_words_of_facts()?;
        let did = self.did.unwrap_or_default();
        match (about, did.starts_with(SIGNALS)) {
            (About::People, true) => return Err(Wrong::OnlyWithUs),
            (About::Companies, false) => return Err(Wrong::NoPersons),
            _ => {}
        }
        Ok(When::Did {
            did,
            with: self.with,
            without: self.without,
            once_for: self.once_for,
            half_in: self.half_in.ok_or(Wrong::NoFading)?,
        })
    }

    fn fact(self, about: About) -> Result<When, Wrong> {
        if about == About::People {
            return Err(Wrong::OnlyWithUs);
        }
        self.refuse_words_of_happenings()?;
        let test = match (self.from, self.to, self.one_of) {
            (None, None, Some(words)) => Test::OneOf(words),
            (None, None, None) | (_, _, Some(_)) => return Err(Wrong::Test),
            (from, to, None) => {
                let is_range = from.unwrap_or(f64::MIN) <= to.unwrap_or(f64::MAX);
                if !is_range {
                    return Err(Wrong::Test);
                }
                Test::Between(from, to)
            }
        };
        Ok(When::Fact {
            fact: self.fact.unwrap_or_default(),
            test,
        })
    }

    fn active_people(self, about: About) -> Result<When, Wrong> {
        if about == About::People {
            return Err(Wrong::OnlyWithUs);
        }
        self.refuse_words_of_happenings()?;
        self.refuse_words_of_facts()?;
        let time = self.active_people.unwrap_or_default();
        let days = time.strip_suffix(" days").or(time.strip_suffix(" day"));
        let days: u16 = days.and_then(|days| days.parse().ok()).ok_or(Wrong::Time)?;
        if !(1..=365).contains(&days) {
            return Err(Wrong::Time);
        }
        Ok(When::ActivePeople { days })
    }

    fn refuse_words_of_facts(&self) -> Result<(), Wrong> {
        let has_range = self.from.is_some() || self.to.is_some();
        match () {
            () if has_range => Err(Wrong::NotHere("from")),
            () if self.one_of.is_some() => Err(Wrong::NotHere("one_of")),
            () => Ok(()),
        }
    }

    fn refuse_words_of_happenings(&self) -> Result<(), Wrong> {
        match () {
            () if !self.with.is_empty() => Err(Wrong::NotHere("where")),
            () if !self.without.is_empty() => Err(Wrong::NotHere("not_where")),
            () if self.once_for.is_some() => Err(Wrong::NotHere("once_for")),
            () if self.half_in.is_some() => Err(Wrong::NotHere("half_in")),
            () => Ok(()),
        }
    }
}
