// SPDX-License-Identifier: Apache-2.0
//! What one person got and followed before something happened. A module that knows some of it declares a trail.
//!
//! It is asked once for each result, when the result is there. For somebody who did nothing, nobody asks, and nothing is
//! written down about them.

use ever_pinler_core::contract::{Answer, CallError, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::record::RecordRef;
use ever_pinler_inbox_api::GroupId;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// How many ids one person has at most: their own, and those of people who were merged with them.
pub const MAX_CONTACTS: usize = 20;

/// How many steps one answer holds at most.
pub const MAX_STEPS: usize = 100;

/// The longest path of a page, in characters.
pub const LONGEST_PATH: usize = 500;

/// The longest mark or words of a step, in characters.
const LONGEST_WORDS: usize = 200;

/// A module that knows steps of people. The value says everything; what it knows comes with [`TrailAsked`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrailDecl {
    /// Its name, such as `forms.answers`.
    pub name: DeclName,
}

/// Which steps are wanted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrailAsked {
    /// The project.
    pub project: ProjectId,
    /// The ids of one person, 1 to [`MAX_CONTACTS`].
    pub contacts: Vec<ContactId>,
    /// From this moment on.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub from: OffsetDateTime,
    /// Until this moment, which still counts: it is the one at which the result happened.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub until: OffsetDateTime,
    /// How many at most, up to [`MAX_STEPS`].
    pub limit: u16,
}

/// What the person did.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum StepHow {
    /// Something was sent to them and arrived. It is shown, and no result is ever given to it.
    Got,
    /// They clicked a link. A click of a machine is no step, and neither is a mail that was opened.
    Followed,
    /// They answered. An answer that a program wrote is no step.
    Answered,
    /// They confirmed a sign-up.
    Joined,
    /// They filled in a form.
    FilledIn,
}

/// One step of a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrailStep {
    /// When.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub at: OffsetDateTime,
    /// What.
    pub how: StepHow,
    /// The record it belongs to: the e-mail, the conversation, the form. Another module can own it.
    pub record: RecordRef,
    /// The messages it went out with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<GroupId>,
    /// The version of the text, as a record of the module that keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<RecordRef>,
    /// The words of the link that was clicked. Never a word the person wrote, and nothing that tells who they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// From where the person arrived, when they joined or filled in a form and it is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrival: Option<Arrival>,
}

/// From where somebody arrived at a page of the project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Arrival {
    /// The marks in the address the page was opened with.
    #[serde(default, skip_serializing_if = "ArrivalMarks::is_empty")]
    pub marks: ArrivalMarks,
    /// The host of the page before, small letters, without `www.`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// The page they arrived on, its path without the query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// The five marks an address can carry. They tell where a link stands, never who follows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ArrivalMarks {
    /// `utm_source`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// `utm_medium`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medium: Option<String>,
    /// `utm_campaign`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campaign: Option<String>,
    /// `utm_content`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// `utm_term`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
}

impl Declaration for TrailDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("attribution.trail", 1);
    type Asked = TrailAsked;
    type Answer = Vec<TrailStep>;

    fn name(&self) -> &DeclName {
        &self.name
    }
}

impl TrailAsked {
    /// The steps as they are answered: those of the time that was asked about, the newest first. Where there are more than
    /// the limit, what the person only got is left out before what they did. So a click never disappears behind a hundred
    /// mails. A module gives all it knows of these people and answers with what comes back.
    #[must_use]
    pub fn pick(&self, steps: impl IntoIterator<Item = TrailStep>) -> Vec<TrailStep> {
        let is_asked = |step: &TrailStep| self.from <= step.at && step.at <= self.until;
        let mut steps: Vec<TrailStep> = steps.into_iter().filter(is_asked).collect();
        steps.sort_by_key(|step| (step.how == StepHow::Got, std::cmp::Reverse(step.at)));
        steps.truncate(usize::from(self.limit).min(MAX_STEPS));
        steps.sort_by_key(|step| std::cmp::Reverse(step.at));
        steps
    }

    /// The steps a module answered, after a look at them. One that is of another time or tells who somebody is makes the
    /// whole answer a mistake of the module.
    pub fn steps(&self, told: Vec<TrailStep>) -> Answer<Vec<TrailStep>> {
        if told.len() > usize::from(self.limit) {
            let log = format!("{} steps, asked for at most {}", told.len(), self.limit);
            return Err(wrong_answer(log));
        }
        for step in &told {
            if step.at < self.from || step.at > self.until {
                return Err(wrong_answer("a step of another time"));
            }
            if let Some(problem) = step.problem() {
                return Err(wrong_answer(problem));
            }
        }
        Ok(told)
    }
}

impl TrailStep {
    fn problem(&self) -> Option<&'static str> {
        let words = self.words.as_deref();
        if words.is_some_and(|words| words.contains('@') || !is_short(words, LONGEST_WORDS)) {
            return Some("the words of a step tell who somebody is, or are too long");
        }
        let arrival = self.arrival.as_ref()?;
        if !matches!(self.how, StepHow::Joined | StepHow::FilledIn) {
            return Some("only somebody who joined or filled in a form arrived");
        }
        arrival.problem()
    }
}

impl Arrival {
    /// Whether it tells nothing about from where somebody came. The page they arrived on tells that not either.
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.marks.is_empty() && self.host.is_none()
    }

    /// What is wrong with it, if anything is. Whoever writes one down cuts it first.
    #[must_use]
    pub fn problem(&self) -> Option<&'static str> {
        let marks = self.marks.all();
        if marks.iter().any(|mark| mark.contains('@')) {
            return Some("a mark names an address");
        }
        if marks.iter().any(|mark| !is_short(mark, LONGEST_WORDS)) {
            return Some("a mark is too long");
        }
        let is_host = |host: &str| {
            let has_other = host.contains(['/', ':', '@', '?', ' ']) || host.starts_with("www.");
            !has_other && !host.is_empty() && !host.contains(char::is_uppercase)
        };
        if self.host.as_deref().is_some_and(|host| !is_host(host)) {
            return Some("the host of the page before is none");
        }
        let is_path = |path: &str| {
            path.starts_with('/') && !path.contains(['?', '#']) && is_short(path, LONGEST_PATH)
        };
        if self.path.as_deref().is_some_and(|path| !is_path(path)) {
            return Some("the page they arrived on is no path, or has a query");
        }
        None
    }
}

impl ArrivalMarks {
    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.all().is_empty()
    }

    fn all(&self) -> Vec<&str> {
        let marks = [
            &self.source,
            &self.medium,
            &self.campaign,
            &self.content,
            &self.term,
        ];
        marks.into_iter().filter_map(Option::as_deref).collect()
    }
}

fn is_short(text: &str, most: usize) -> bool {
    text.chars().count() <= most
}

fn wrong_answer(log: impl Into<String>) -> CallError {
    CallError::permanent("wrong_answer", log.into())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use serde_json::json;
    use time::Duration;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    const NOW: OffsetDateTime = datetime!(2026-03-02 09:00 UTC);

    fn asked(limit: u16) -> TrailAsked {
        TrailAsked {
            project: ProjectId(Uuid::from_u128(1)),
            contacts: vec![ContactId(Uuid::from_u128(2))],
            from: NOW - Duration::days(90),
            until: NOW,
            limit,
        }
    }

    fn step(days_before: i64, how: StepHow) -> TrailStep {
        let (module, kind) = (
            ModuleId::from_static("forms"),
            RecordKind::from_static("form"),
        );
        TrailStep {
            at: NOW - Duration::days(days_before),
            how,
            record: RecordRef::new(module, kind, Uuid::from_u128(3)),
            group: None,
            version: None,
            words: None,
            arrival: None,
        }
    }

    fn arrived(arrival: Arrival) -> TrailStep {
        TrailStep {
            arrival: Some(arrival),
            ..step(1, StepHow::FilledIn)
        }
    }

    fn from_directory() -> Arrival {
        Arrival {
            marks: ArrivalMarks::default(),
            host: Some("directory.example".to_owned()),
            path: Some("/pricing".to_owned()),
        }
    }

    #[test]
    fn what_was_followed_stays_when_there_is_too_much() {
        let got = (1..=5).map(|day| step(day, StepHow::Got));
        let all: Vec<TrailStep> = got
            .chain([step(30, StepHow::Followed), step(91, StepHow::Followed)])
            .collect();
        let days = |steps: Vec<TrailStep>| -> Vec<i64> {
            let days = steps.iter().map(|step| (NOW - step.at).whole_days());
            days.collect()
        };
        assert_eq!(days(asked(100).pick(all.clone())), [1, 2, 3, 4, 5, 30]);
        let picked = asked(3).pick(all);
        assert_eq!(days(picked.clone()), [1, 2, 30]);
        assert_eq!(asked(3).steps(picked.clone()), Ok(picked));
    }

    #[test]
    fn a_step_that_tells_who_somebody_is_ends_the_answer() {
        assert_eq!(TrailDecl::DECLARATION.to_string(), "attribution.trail@1");
        let good = arrived(from_directory());
        assert_eq!(asked(9).steps(vec![good.clone()]), Ok(vec![good.clone()]));
        let with = |words: &str| TrailStep {
            words: Some(words.to_owned()),
            ..step(1, StepHow::Followed)
        };
        let clicked = TrailStep {
            how: StepHow::Followed,
            ..good
        };
        for wrong in [
            step(91, StepHow::Followed),
            step(-1, StepHow::Followed),
            with("write to ana@acme.example"),
            with(&"x".repeat(201)),
            clicked,
        ] {
            let mistake = asked(9).steps(vec![wrong.clone()]).expect_err("a mistake");
            assert_eq!(&*mistake.code, "wrong_answer", "{wrong:?}");
        }
        let long = asked(1).steps(vec![step(1, StepHow::Got); 2]);
        let long = long.expect_err("a mistake").log;
        assert_eq!(&*long, "2 steps, asked for at most 1");
    }

    #[test]
    fn an_arrival_holds_marks_a_host_and_a_path_and_nothing_more() {
        let marked = |campaign: &str| Arrival {
            marks: ArrivalMarks {
                campaign: Some(campaign.to_owned()),
                ..ArrivalMarks::default()
            },
            ..Arrival::default()
        };
        let host = |host: &str| Arrival {
            host: Some(host.to_owned()),
            ..Arrival::default()
        };
        let path = |path: &str| Arrival {
            path: Some(path.to_owned()),
            ..Arrival::default()
        };
        for good in [
            from_directory(),
            marked("spring"),
            path("/"),
            Arrival::default(),
        ] {
            assert_eq!(good.problem(), None, "{good:?}");
        }
        for wrong in [
            marked("ana@acme.example"),
            marked(&"x".repeat(201)),
            host("https://directory.example"),
            host("www.directory.example"),
            host("Directory.example"),
            host(""),
            path("pricing"),
            path("/pricing?email=ana"),
            path(&format!("/{}", "x".repeat(LONGEST_PATH))),
        ] {
            assert!(wrong.problem().is_some(), "{wrong:?}");
        }
        assert!(path("/pricing").is_silent() && !from_directory().is_silent());
        assert!(!marked("spring").is_silent());
        let written = json!({ "marks": { "campaign": "spring" } });
        assert_eq!(
            serde_json::to_value(marked("spring")).expect("JSON"),
            written
        );
        let back: Arrival = serde_json::from_value(json!({})).expect("an arrival");
        assert_eq!(back, Arrival::default());
    }
}
