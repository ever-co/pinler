// SPDX-License-Identifier: Apache-2.0
//! Figures of days against their own past: an unusual day, a start after quiet weeks, a rise, a line that is crossed.
//!
//! The numbers of the rules stand in a file that a person can read. A day that could not be read is a gap: it is never
//! taken for 0, and a rule waits until it has its days again. Two rules for one day are one finding, the stronger one.
//!
//! ```
//! use ever_pinler_number_rules::{Kind, Row, Rule, Rules, judge};
//!
//! let rules = Rules::read("
//! past_days: 30
//! least: 5
//! least_spread: 1
//! flat_part: 0.1
//! told_days: 7
//! unusual: { days: 7, more: 3.5, far_more: 5.0 }
//! own_numbers: { days: 5, more: 2.0 }
//! moves_again: { quiet_days: 14, more_than: 5 }
//! rises: { short_days: 7, long_days: 30, known_days: 21, times: 2.0, days_in_a_row: 3 }
//! ").unwrap();
//! let days = [48.0, 50.0, 52.0, 47.0, 51.0, 50.0, 53.0, 214.0].map(Some);
//! let found = judge(&rules, &Row::of(&days, Kind::Amount)).unwrap();
//! assert_eq!(found.rule, Rule::FarMore);
//! assert_eq!(found.value, 214.0);
//! ```

mod judge;
mod rules;
mod words;

use serde::Deserialize;

pub use judge::judge;
pub use rules::{MovesAgain, OwnNumbers, Rises, Rules, Unread, Unusual};
pub use words::Words;

/// What a figure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// So many on this day, such as downloads or sign-ups.
    Amount,
    /// So many in all, such as stars. Its change from the day before is what the rules look at, apart from a line.
    Level,
}

/// A line that a person set. It is crossed on the day on which a figure lies beyond it and the one before did not.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Line {
    /// Tells a figure that is less than this.
    Below(f64),
    /// Tells a figure that is more than this.
    Above(f64),
}

/// The figures of one thing, a day each, in their order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row<'a> {
    /// The last one is the day that is asked about, and it has to be over. `None` is a day that could not be read.
    pub days: &'a [Option<f64>],
    /// What the figures are.
    pub kind: Kind,
    /// Whether they count what happens in Pinler itself, such as new people.
    pub is_own: bool,
    /// The line of a person.
    pub line: Option<Line>,
}

impl<'a> Row<'a> {
    /// Figures from outside, without a line.
    #[must_use]
    pub const fn of(days: &'a [Option<f64>], kind: Kind) -> Self {
        Self {
            days,
            kind,
            is_own: false,
            line: None,
        }
    }
}

/// What can be said about a day, the strongest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Rule {
    /// The line of a person is crossed.
    LineCrossed,
    /// Something happens after quiet weeks.
    MovesAgain,
    /// Far more than usual.
    FarMore,
    /// More than usual.
    More,
    /// It rises for days.
    Rises,
    /// More of our own than usual.
    OwnJump,
}

/// What was found about a day, with the numbers that show it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finding {
    /// What can be said.
    pub rule: Rule,
    /// The figure of the day. Of a level it is the change, and for a line the level itself.
    pub value: f64,
    /// What it is held against.
    pub against: Against,
}

/// What a figure is held against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Against {
    /// The days before.
    Usual(Usual),
    /// So many days without a change.
    Quiet(usize),
    /// Two means.
    Means {
        /// The mean of the short time and its days.
        short: (f64, usize),
        /// The mean of the long time and its days.
        long: (f64, usize),
    },
    /// A line, and the figure before.
    Line {
        /// The line of the person.
        line: f64,
        /// The figure of the last day that was read before.
        before: f64,
    },
}

/// The usual figures of a day. The lowest and the highest tenth of the days are left out, at least one of each.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Usual {
    /// The least of them.
    pub least: f64,
    /// The middle one of all days.
    pub middle: f64,
    /// The most of them.
    pub most: f64,
    /// Over how many days before they were looked for, with those that could not be read.
    pub days: usize,
}
