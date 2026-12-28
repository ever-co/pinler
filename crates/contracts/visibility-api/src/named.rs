// SPDX-License-Identifier: Apache-2.0
//! Who the stored answers name, counted from the answers themselves, `visibility.named@1`.
//!
//! The figures of `visibility.figures@1` are shares by days in UTC, each pair of prompt and engine weighing the same.
//! A page that shows answers beside other measurements needs plain counts over spans it cuts itself, for several
//! projects in one question.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::span::Span;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most projects one question names.
pub const MOST_NAMED_PROJECTS: usize = 200;

/// The most spans one question holds: the days of a year, and the year before it as one.
pub const MOST_NAMED_SPANS: usize = 367;

/// The answers of several projects that name each project's own brand, counted over the same spans.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct NamedSpansAsked {
    /// 1 to [`MOST_NAMED_PROJECTS`] projects.
    pub projects: Vec<ProjectId>,
    /// 1 to [`MOST_NAMED_SPANS`] spans that follow each other, the oldest first.
    pub spans: Vec<Span>,
}

impl NamedSpansAsked {
    /// All spans as one. Refuses numbers out of range and spans that do not follow each other. Whoever implements the
    /// contract asks this first.
    pub fn check(&self) -> Answer<Span> {
        let (projects, spans) = (self.projects.len(), self.spans.len());
        let in_range = (1..=MOST_NAMED_PROJECTS).contains(&projects)
            && (1..=MOST_NAMED_SPANS).contains(&spans);
        let whole = Span::whole(&self.spans).filter(|_| in_range);
        whole.ok_or_else(|| {
            let log = format!("answers of {projects} projects over {spans} spans");
            CallError::permanent("out_of_range", log)
        })
    }
}

/// The answers of a span.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct AnswersNaming {
    /// How many there are, those that name nobody too.
    pub answers: u32,
    /// How many of them name the brand of the project.
    pub named: u32,
}

/// The answers of one project over the spans of a question.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ProjectNamed {
    /// The project.
    pub project: ProjectId,
    /// One for each span, in the order of the spans. Nothing for a span without an answer.
    pub spans: Vec<Option<AnswersNaming>>,
}

/// The companies the answers of a project name in a span.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct NamedCompaniesAsked {
    /// The project.
    pub project: ProjectId,
    /// The span.
    pub span: Span,
}

/// A company the project follows, and how often the answers name it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct NamedCompany {
    /// Its name.
    pub name: String,
    /// The host of its site. Nothing for one that is followed by name alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// It is the brand of the project.
    pub own: bool,
    /// How many answers name it, at least one.
    pub answers: u32,
}

/// Who the answers of a project name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct NamedCompanies {
    /// How many answers there are, those that name nobody too.
    pub answers: u32,
    /// The companies they name: the most named first, then the brand, then by name.
    pub companies: Vec<NamedCompany>,
}

contract! {
    /// Who the answers of the projects of the workspace a call is for name.
    ///
    /// Only an answer that was read and says something counts, once: at the time its sample was due, or, when it was
    /// imported, at the time it was asked. A company no judge has ruled on yet counts as named, as it does by names
    /// alone; one that was merged into another counts for that one.
    pub trait NamedInAnswers = "visibility.named" @ 1, Service {
        /// How many answers of each project name its brand, for each span. A project of another workspace, without a
        /// brand, or without an answer in these spans is left out; the others come in the order asked. It costs the
        /// same for one project as for all of them.
        fn named_spans(NamedSpansAsked) -> Vec<ProjectNamed> as "named-spans", resend Safe;
        /// The companies of a project that the answers of a span name. No answers for a project of another workspace.
        fn named_companies(NamedCompaniesAsked) -> NamedCompanies as "named-companies", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn both_questions_only_read() {
        let operations = <dyn NamedInAnswers as Contract>::operations();
        let marks: Vec<Resend> = operations.iter().map(|one| one.resend).collect();
        assert_eq!(marks, [Resend::Safe; 2]);
        let name = <dyn NamedInAnswers as Contract>::CONTRACT.to_string();
        assert_eq!(name, "visibility.named@1");
    }

    #[test]
    fn a_question_names_projects_and_spans_in_order() {
        let start = datetime!(2026-03-01 00:00 UTC);
        let day = |place: i64| {
            let from = start + time::Duration::days(place);
            Span::new(from, from + time::Duration::days(1))
        };
        let asked = |projects: usize, spans: Vec<Span>| NamedSpansAsked {
            projects: vec![ProjectId(Uuid::nil()); projects],
            spans,
        };
        let most = asked(MOST_NAMED_PROJECTS, (0..367).map(day).collect());
        let whole = most.check().expect("in range");
        assert_eq!(whole.from, start);
        let wrong = [
            asked(0, vec![day(0)]),
            asked(MOST_NAMED_PROJECTS + 1, vec![day(0)]),
            asked(1, Vec::new()),
            asked(1, (0..368).map(day).collect()),
            asked(1, vec![day(1), day(0)]),
        ];
        for one in wrong {
            assert_eq!(one.check().expect_err("refused").code, "out_of_range");
        }
    }
}
