// SPDX-License-Identifier: Apache-2.0
//! How much assistants may do, `data/limits.yaml`.

use ever_pinler_agents_api::Usd;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::Date;

time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The file this build comes with.
pub const FILE: &str = include_str!("../../data/limits.yaml");

/// Every number of the module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Limits of assistants")]
pub struct Limits {
    /// When the numbers were chosen.
    #[serde(with = "day")]
    #[schemars(with = "String", extend("format" = "date"))]
    pub dated: Date,
    /// How many assistants a project has at most.
    #[schemars(range(min = 1))]
    pub assistants: u32,
    /// The limits of one run.
    pub run: OfARun,
    /// How many runs of a project begin on one day without a click.
    pub starts_a_day: StartsADay,
    /// The limits of one question to a model.
    pub question: OfAQuestion,
    /// The limits of what Pinler knows about a project.
    pub facts: OfFacts,
    /// How much of a run is kept, and how long.
    pub log: OfTheLog,
    /// The limits in money, to begin with.
    pub money: Money,
    /// What pauses an assistant by itself.
    pub pauses_after: PausesAfter,
}

/// The limits of one run. Whichever comes first ends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfARun {
    /// How many work at the same time.
    pub at_once: AtOnce,
    /// Questions to a model.
    #[schemars(range(min = 1))]
    pub questions: u32,
    /// Calls of tools.
    #[schemars(range(min = 1))]
    pub calls: u32,
    /// Units of text, in questions and answers together.
    #[schemars(range(min = 1))]
    pub units: u64,
    /// Minutes of work.
    #[schemars(range(min = 1))]
    pub minutes: u32,
    /// Days it waits for a person.
    #[schemars(range(min = 1))]
    pub waits_days: u32,
    /// Findings it writes down.
    #[schemars(range(min = 1))]
    pub findings: u32,
}

/// How many runs work at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AtOnce {
    /// Of one assistant.
    #[schemars(range(min = 1))]
    pub assistant: u32,
    /// In one project.
    #[schemars(range(min = 1))]
    pub project: u32,
    /// On this installation.
    #[schemars(range(min = 1))]
    pub installation: u32,
}

/// How many runs of a project begin on one day without a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StartsADay {
    /// By other modules, such as an automation.
    pub by_modules: u32,
    /// By programs with a key.
    pub by_keys: u32,
}

/// The limits of one question to a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfAQuestion {
    /// How many UTF-16 units of text count as one unit.
    #[schemars(range(min = 1))]
    pub text_of_a_unit: u32,
    /// The longest question, in units.
    #[schemars(range(min = 1))]
    pub units: u32,
    /// The longest answer, in units.
    #[schemars(range(min = 1))]
    pub answer_units: u32,
    /// How many uses of an ability one answer can ask for.
    #[schemars(range(min = 1))]
    pub calls_at_once: u32,
    /// How much of one answer of a tool a model sees, in characters.
    #[schemars(range(min = 1))]
    pub tool_answer: u32,
}

/// The limits of what Pinler knows about a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfFacts {
    /// How many a project has.
    #[schemars(range(min = 1))]
    pub in_a_project: u32,
    /// How long one is, in characters.
    #[schemars(range(min = 1))]
    pub length: u32,
    /// How many go with one question.
    #[schemars(range(min = 1))]
    pub in_a_question: u32,
}

/// How much of a run is kept, and how long.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfTheLog {
    /// How much of one answer of a tool is kept, in characters.
    #[schemars(range(min = 1))]
    pub tool_answer: u32,
    /// How many days raw texts are kept.
    #[schemars(range(min = 1))]
    pub raw_days: u32,
    /// How many months the lines are kept.
    #[schemars(range(min = 1))]
    pub line_months: u32,
}

/// The limits in money, to begin with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Money {
    /// For one run.
    pub run: Usd,
    /// For one assistant on one day.
    pub day: Usd,
    /// For one assistant in one month.
    pub month: Usd,
    /// For all assistants of a project in one month.
    pub project_month: Usd,
    /// A single paid call over this asks each time.
    pub asks_above: Usd,
}

/// What pauses an assistant by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PausesAfter {
    /// So many results in a row that nobody opened.
    #[schemars(range(min = 1))]
    pub unread: u32,
    /// So many runs in a row that failed.
    #[schemars(range(min = 1))]
    pub failed: u32,
}

/// Why a file of limits cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum WrongLimits {
    /// It is no YAML of this form.
    #[error("the limits of assistants cannot be read: {0}")]
    Form(#[from] serde_saphyr::Error),
    /// Numbers of it contradict what they are for. Each is named.
    #[error("the limits of assistants are wrong: {}", .0.join("; "))]
    Numbers(Vec<String>),
}

impl Limits {
    /// Reads a file of limits.
    pub fn read(text: &str) -> Result<Self, WrongLimits> {
        let limits: Self = serde_saphyr::from_str(text)?;
        let problems = limits.problems();
        if problems.is_empty() {
            return Ok(limits);
        }
        Err(WrongLimits::Numbers(problems))
    }

    /// How many units a text of so many UTF-16 units counts, rounded up.
    #[must_use]
    pub fn units_of(&self, utf16: usize) -> u64 {
        let text = u64::try_from(utf16).unwrap_or(u64::MAX);
        text.div_ceil(u64::from(self.question.text_of_a_unit.max(1)))
    }

    fn problems(&self) -> Vec<String> {
        let Self {
            run,
            question,
            facts,
            log,
            money,
            pauses_after,
            ..
        } = self;
        let more_than_nothing = [
            ("assistants", self.assistants),
            ("run.at_once.assistant", run.at_once.assistant),
            ("run.questions", run.questions),
            ("run.calls", run.calls),
            ("run.minutes", run.minutes),
            ("run.waits_days", run.waits_days),
            ("run.findings", run.findings),
            ("question.text_of_a_unit", question.text_of_a_unit),
            ("question.units", question.units),
            ("question.answer_units", question.answer_units),
            ("question.calls_at_once", question.calls_at_once),
            ("question.tool_answer", question.tool_answer),
            ("facts.length", facts.length),
            ("facts.in_a_question", facts.in_a_question),
            ("log.tool_answer", log.tool_answer),
            ("log.raw_days", log.raw_days),
            ("log.line_months", log.line_months),
            ("pauses_after.unread", pauses_after.unread),
            ("pauses_after.failed", pauses_after.failed),
        ];
        let nothing = more_than_nothing.iter().filter(|(_, number)| *number == 0);
        let mut problems: Vec<String> = nothing
            .map(|(name, _)| format!("{name} has to be more than 0"))
            .collect();
        let whole_question = u64::from(question.units) + u64::from(question.answer_units);
        let in_order: [(&str, u64, &str, u64); 8] = [
            (
                "run.at_once.assistant",
                run.at_once.assistant.into(),
                "run.at_once.project",
                run.at_once.project.into(),
            ),
            (
                "run.at_once.project",
                run.at_once.project.into(),
                "run.at_once.installation",
                run.at_once.installation.into(),
            ),
            (
                "facts.in_a_question",
                facts.in_a_question.into(),
                "facts.in_a_project",
                facts.in_a_project.into(),
            ),
            (
                "question.units with question.answer_units",
                whole_question,
                "run.units",
                run.units,
            ),
            (
                "money.run",
                money.run.micros(),
                "money.day",
                money.day.micros(),
            ),
            (
                "money.day",
                money.day.micros(),
                "money.month",
                money.month.micros(),
            ),
            (
                "money.month",
                money.month.micros(),
                "money.project_month",
                money.project_month.micros(),
            ),
            // The oldest texts of the log go before the lines about them.
            (
                "log.raw_days",
                log.raw_days.into(),
                "the days of log.line_months",
                u64::from(log.line_months) * 28,
            ),
        ];
        for (small, less, large, more) in in_order {
            if less > more {
                problems.push(format!("{small} is more than {large}"));
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_this_build_is_right() {
        let limits = Limits::read(FILE).expect("the limits");
        assert_eq!(limits.money.run.micros(), 1_000_000);
        assert_eq!(limits.run.units, 200_000);
        assert_eq!(limits.units_of(7), 3, "rounded up");
        assert_eq!(limits.units_of(0), 0);
    }

    #[test]
    fn a_wrong_number_is_named() {
        let table = [
            (
                "questions: 40",
                "questions: 0",
                "run.questions has to be more than 0",
            ),
            (
                "text_of_a_unit: 3",
                "text_of_a_unit: 0",
                "question.text_of_a_unit has to be more than 0",
            ),
            (
                "run: 1.00,",
                "run: 2.01,",
                "money.run is more than money.day",
            ),
            (
                "month: 5.00",
                "month: 1.99",
                "money.day is more than money.month",
            ),
            (
                "project: 2,",
                "project: 21,",
                "run.at_once.project is more than run.at_once.installation",
            ),
            (
                "units: 200000",
                "units: 14999",
                "question.units with question.answer_units is more than run.units",
            ),
            (
                "in_a_question: 40",
                "in_a_question: 501",
                "facts.in_a_question is more than facts.in_a_project",
            ),
        ];
        for (from, to, expected) in table {
            let changed = FILE.replacen(from, to, 1);
            assert_ne!(changed, FILE, "{from}");
            let wrong = Limits::read(&changed).expect_err(to).to_string();
            assert_eq!(
                wrong,
                format!("the limits of assistants are wrong: {expected}")
            );
        }
        for (from, to) in [
            ("minutes: 30", "minutes: -1"),
            ("calls: 100", "call: 100"),
            ("run: 1.00,", "run: free,"),
        ] {
            let changed = FILE.replacen(from, to, 1);
            assert_ne!(changed, FILE, "{from}");
            let wrong = Limits::read(&changed).expect_err(to);
            assert!(matches!(wrong, WrongLimits::Form(_)), "{wrong}");
        }
    }
}
