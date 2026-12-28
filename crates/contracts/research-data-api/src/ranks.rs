// SPDX-License-Identifier: Apache-2.0
//! Where the keywords of several projects stood, over spans of time.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::span::Span;
use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most projects one question about ranks names.
pub const MAX_RANK_PROJECTS: usize = 200;

/// The most spans one question about ranks holds: the days of a year, and the year before it as one.
pub const MAX_RANK_SPANS: usize = 367;

/// The ranks of several projects, each counted over the same spans.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RankSpansAsked {
    /// 1 to [`MAX_RANK_PROJECTS`] projects.
    pub projects: Vec<ProjectId>,
    /// 1 to [`MAX_RANK_SPANS`] spans that follow each other, the oldest first.
    pub spans: Vec<Span>,
}

impl RankSpansAsked {
    /// All spans as one. Refuses numbers out of range and spans that do not follow each other. Whoever implements the
    /// contract asks this first.
    pub fn check(&self) -> Answer<Span> {
        let (projects, spans) = (self.projects.len(), self.spans.len());
        let in_range =
            (1..=MAX_RANK_PROJECTS).contains(&projects) && (1..=MAX_RANK_SPANS).contains(&spans);
        let whole = Span::whole(&self.spans).filter(|_| in_range);
        whole.ok_or_else(|| {
            let log = format!("ranks of {projects} projects over {spans} spans");
            CallError::permanent("out_of_range", log)
        })
    }
}

/// How many keywords stood in each group of positions. A keyword is in one group only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct RankCounts {
    /// Positions 1 to 3.
    pub top3: u32,
    /// Positions 4 to 10.
    pub top10: u32,
    /// Positions 11 to 20.
    pub top20: u32,
    /// Positions 21 to 50.
    pub top50: u32,
    /// Positions 51 to 100.
    pub top100: u32,
    /// Looked for and not found, or below position 100.
    pub not_found: u32,
}

impl RankCounts {
    /// Every keyword that was looked for.
    #[must_use]
    pub const fn keywords(&self) -> u32 {
        self.first_page() + self.top20 + self.top50 + self.top100 + self.not_found
    }

    /// The keywords in positions 1 to 10.
    #[must_use]
    pub const fn first_page(&self) -> u32 {
        self.top3 + self.top10
    }

    /// Counts a keyword at this position. Nothing for one that was looked for and not found.
    pub const fn add(&mut self, position: Option<u32>) {
        let group = match position {
            Some(1..=3) => &mut self.top3,
            Some(4..=10) => &mut self.top10,
            Some(11..=20) => &mut self.top20,
            Some(21..=50) => &mut self.top50,
            Some(51..=100) => &mut self.top100,
            _ => &mut self.not_found,
        };
        *group += 1;
    }
}

/// The ranks of one project over the spans of a question.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ProjectRanks {
    /// The project.
    pub project: ProjectId,
    /// One for each span, in the order of the spans. Nothing for a span in which no keyword was looked for.
    pub spans: Vec<Option<RankCounts>>,
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::*;

    #[test]
    fn a_keyword_counts_in_the_group_of_its_position() {
        let mut counts = RankCounts::default();
        let positions = [1, 3, 4, 10, 11, 20, 21, 50, 51, 100, 101];
        for position in positions {
            counts.add(Some(position));
        }
        counts.add(None);
        let expected = RankCounts {
            top3: 2,
            top10: 2,
            top20: 2,
            top50: 2,
            top100: 2,
            not_found: 2,
        };
        assert_eq!(counts, expected);
        assert_eq!((counts.keywords(), counts.first_page()), (12, 4));
    }

    #[test]
    fn a_question_names_projects_and_spans_in_order() {
        let start = datetime!(2026-03-01 00:00 UTC);
        let day = |place: i64| {
            let from = start + time::Duration::days(place);
            Span::new(from, from + time::Duration::days(1))
        };
        let asked = |projects: usize, spans: Vec<Span>| RankSpansAsked {
            projects: vec![ProjectId(Uuid::nil()); projects],
            spans,
        };
        let year = asked(MAX_RANK_PROJECTS, (0..367).map(day).collect());
        let whole = year.check().expect("in range");
        assert_eq!((whole.until - whole.from).whole_days(), 367);
        let wrong = [
            asked(0, vec![day(0)]),
            asked(MAX_RANK_PROJECTS + 1, vec![day(0)]),
            asked(1, Vec::new()),
            asked(1, (0..368).map(day).collect()),
            asked(1, vec![day(0), day(2)]),
        ];
        for one in wrong {
            assert_eq!(one.check().expect_err("refused").code, "out_of_range");
        }
    }
}
