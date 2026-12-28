// SPDX-License-Identifier: Apache-2.0
//! A number of our own that is compared with its past, such as the new people of a day.

use ever_pinler_core::contract::{Answer, CallError, ContractRef};
use ever_pinler_core::declaration::Declaration;
use ever_pinler_core::name::DeclName;
use ever_pinler_core::span::Span;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::kind::InTwo;

/// How many days one question covers at most.
pub const LONGEST_COUNT: usize = 62;

/// The longest words of a number, in characters.
const WORDS_LENGTH: usize = 60;

/// A count of a day that a part of Pinler offers: `signals.own-number@1`.
///
/// The part answers with counts and nothing else. Nobody asks it whom it counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OwnNumberDecl {
    /// Its name, such as `people.new`. A watch keeps it.
    pub name: DeclName,
    /// What people call it, such as "New people".
    pub title: InTwo,
    /// How it reads after a number, such as "new people".
    pub new: InTwo,
}

/// The question how many there were on each of these days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AskCounts {
    /// The project.
    pub project: ProjectId,
    /// The days, the oldest first, each from its first moment to the first of the next one. They are the days of the
    /// project, so the part needs no time zone of its own, and each of them is over.
    pub days: Vec<Span>,
}

/// How many there were on a day. Nothing when the part does not know it, such as a day before it began to count: that is a
/// gap, and never 0.
pub type DayCount = Option<u64>;

impl AskCounts {
    /// Refuses no day, more than [`LONGEST_COUNT`], and days that do not follow each other. Whoever answers asks this first.
    pub fn check(&self) -> Answer<()> {
        let count = self.days.len();
        if (1..=LONGEST_COUNT).contains(&count) && Span::whole(&self.days).is_some() {
            return Ok(());
        }
        let log = format!("{count} days, and 1 to {LONGEST_COUNT} in a row are counted at once");
        Err(CallError::permanent("wrong_days", log))
    }
}

impl OwnNumberDecl {
    /// Whether an answer has one count for each day of the question. Whoever asks looks at this first, so that no count
    /// lands on another day.
    pub fn check(&self, asked: &AskCounts, counts: &[DayCount]) -> Answer<()> {
        let (days, answered) = (asked.days.len(), counts.len());
        if days == answered {
            return Ok(());
        }
        let log = format!("{}: {answered} counts for {days} days", self.name);
        Err(CallError::permanent("wrong_answer", log))
    }
}

impl Declaration for OwnNumberDecl {
    const DECLARATION: ContractRef = ContractRef::from_static("signals.own-number", 1);
    type Asked = AskCounts;
    type Answer = Vec<DayCount>;

    fn name(&self) -> &DeclName {
        &self.name
    }

    fn problems(&self) -> Vec<String> {
        let words = [
            ("title", &self.title.en),
            ("title", &self.title.de),
            ("words after a number", &self.new.en),
            ("words after a number", &self.new.de),
        ];
        let is_wrong = |text: &str| {
            let length = text.trim().chars().count();
            !(1..=WORDS_LENGTH).contains(&length) || text.contains(['{', '}'])
        };
        let wrong = words.into_iter().filter(|(_, text)| is_wrong(text));
        wrong
            .map(|(what, text)| {
                format!(
                    "its {what} \"{text}\" needs 1 to {WORDS_LENGTH} characters, without a bracket"
                )
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    fn two(en: &str, de: &str) -> InTwo {
        InTwo {
            en: en.to_owned(),
            de: de.to_owned(),
        }
    }

    fn new_people() -> OwnNumberDecl {
        OwnNumberDecl {
            name: DeclName::from_static("people.new"),
            title: two("New people", "Neue Leute"),
            new: two("new people", "neue Leute"),
        }
    }

    fn ask(days: usize) -> AskCounts {
        let first = datetime!(2026-03-01 23:00 UTC);
        let day = |number| {
            let from = first + Duration::DAY * number;
            Span::new(from, from + Duration::DAY)
        };
        AskCounts {
            project: ProjectId(Uuid::nil()),
            days: (0..i32::try_from(days).expect("a small number"))
                .map(day)
                .collect(),
        }
    }

    #[test]
    fn a_number_has_words_in_both_languages() {
        assert_eq!(new_people().problems(), [] as [String; 0]);
        let wrong = OwnNumberDecl {
            title: two(" ", "Neue {Leute}"),
            ..new_people()
        };
        let problems = wrong.problems();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[1].contains("Neue {Leute}"));
    }

    #[test]
    fn days_follow_each_other() {
        for days in [1, LONGEST_COUNT] {
            assert_eq!(ask(days).check(), Ok(()));
        }
        let mut with_a_hole = ask(3);
        with_a_hole.days.remove(1);
        for wrong in [ask(0), ask(LONGEST_COUNT + 1), with_a_hole] {
            assert_eq!(wrong.check().expect_err("a mistake").code, "wrong_days");
        }
    }

    #[test]
    fn an_answer_has_one_count_for_each_day() {
        let number = new_people();
        assert_eq!(number.check(&ask(2), &[Some(4), None]), Ok(()));
        let short = number.check(&ask(2), &[Some(4)]);
        assert_eq!(short.expect_err("a mistake").code, "wrong_answer");
    }
}
