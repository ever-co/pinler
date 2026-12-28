// SPDX-License-Identifier: Apache-2.0
//! A number and the lines that it is made of.

use std::collections::BTreeMap;

use time::Date;

/// A score on one day. Its lines add up to the number.
#[derive(Debug, Clone, PartialEq)]
pub struct Score {
    /// The reasons, the most points first.
    pub lines: Vec<Line>,
    /// How many older things matched a rule and count nothing any more.
    pub gone: u32,
}

/// One reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// The place of its rule, counted from 0.
    pub rule: usize,
    /// The points, never 0.
    pub points: i32,
    /// The day on which it happened, or from which the fact is known.
    pub on: Option<Date>,
    /// How often. For active people, how many.
    pub times: u32,
    /// The settings of what happened, such as which form. For a fact its name and what it says.
    pub with: BTreeMap<String, String>,
}

impl Score {
    /// The points of all lines together.
    #[must_use]
    pub fn sum(&self) -> i32 {
        let points = self.lines.iter().map(|line| line.points);
        points.fold(0, i32::saturating_add)
    }

    /// The number that is shown: the sum, between 0 and 100.
    #[must_use]
    pub fn value(&self) -> i32 {
        self.sum().clamp(0, 100)
    }

    /// The same score with at most so many lines, or one for each rule when that is more. The weakest lines of a rule
    /// become one, without its settings and with the newest day, so the lines still add up.
    #[must_use]
    pub fn with_at_most(mut self, lines: usize) -> Self {
        if self.lines.len() <= lines {
            return self;
        }
        let mut rules: Vec<usize> = self.lines.iter().map(|line| line.rule).collect();
        rules.sort_unstable();
        rules.dedup();
        self.lines
            .sort_by_key(|line| std::cmp::Reverse(line.points.abs()));
        let rest = self.lines.split_off(lines.saturating_sub(rules.len()));
        let mut joined: BTreeMap<usize, Line> = BTreeMap::new();
        for line in rest {
            joined
                .entry(line.rule)
                .and_modify(|all| {
                    all.points = all.points.saturating_add(line.points);
                    all.times = all.times.saturating_add(line.times);
                    all.on = all.on.max(line.on);
                    all.with.clear();
                })
                .or_insert(line);
        }
        self.lines.extend(joined.into_values());
        self.sort();
        self
    }

    pub(crate) fn sort(&mut self) {
        self.lines.sort_by(|one, other| {
            other
                .points
                .cmp(&one.points)
                .then(other.on.cmp(&one.on))
                .then(one.rule.cmp(&other.rule))
                .then(one.with.cmp(&other.with))
        });
    }
}
