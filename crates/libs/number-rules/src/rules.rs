// SPDX-License-Identifier: Apache-2.0
//! The numbers of the rules, as their file has them.

use schemars::JsonSchema;
use serde::Deserialize;

/// The numbers of all rules.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    /// The usual comes from so many days before. A day that could not be read counts neither as a day nor as 0.
    #[schemars(range(min = 5, max = 366))]
    pub past_days: usize,
    /// A figure below this raises nothing, apart from a line.
    #[schemars(range(min = 0))]
    pub least: f64,
    /// The spread is how far a day usually lies from the usual. It is at least this.
    #[schemars(range(min = 0.001))]
    pub least_spread: f64,
    /// Where most days are the same there is no spread, and one more would be far more than usual. There it is this part
    /// of the usual.
    #[schemars(range(min = 0))]
    pub flat_part: f64,
    /// A day that is no further out than the last one is not told again. That one lies at most so many days back.
    #[schemars(range(min = 0))]
    pub told_days: usize,
    /// More than usual, and far more.
    pub unusual: Unusual,
    /// The same for our own numbers, which are small.
    pub own_numbers: OwnNumbers,
    /// A start after quiet weeks.
    pub moves_again: MovesAgain,
    /// A rise over days.
    pub rises: Rises,
}

/// When a day is unusual. A distance is how many times the spread a day lies above the usual, in the measure of a
/// standard deviation.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Unusual {
    /// So many days before have to be known.
    #[schemars(range(min = 3))]
    pub days: usize,
    /// More than usual begins above this distance.
    #[schemars(range(min = 0.001))]
    pub more: f64,
    /// Far more than usual begins above this distance.
    #[schemars(range(min = 0.001))]
    pub far_more: f64,
}

/// When a day of our own numbers is told.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OwnNumbers {
    /// So many days before have to be known.
    #[schemars(range(min = 3))]
    pub days: usize,
    /// It is told above this distance.
    #[schemars(range(min = 0.001))]
    pub more: f64,
}

/// When something moves again.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovesAgain {
    /// So many days without a change.
    #[schemars(range(min = 1))]
    pub quiet_days: usize,
    /// Then more than this.
    #[schemars(range(min = 0))]
    pub more_than: f64,
}

/// When something rises.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Rises {
    /// The days of the short time. All of them have to be known.
    #[schemars(range(min = 1))]
    pub short_days: usize,
    /// The days of the long time. The short one is a part of it.
    #[schemars(range(min = 2))]
    pub long_days: usize,
    /// So many days of the long time have to be known.
    #[schemars(range(min = 1))]
    pub known_days: usize,
    /// The short mean is more than so many times the long one.
    #[schemars(range(min = 1))]
    pub times: f64,
    /// On so many days in a row. It is told on the last of them, once.
    #[schemars(range(min = 1))]
    pub days_in_a_row: usize,
}

/// The file of the rules cannot be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("The rules for numbers cannot be read: {0}")]
pub struct Unread(String);

impl Rules {
    /// The rules of a file.
    pub fn read(yaml: &str) -> Result<Self, Unread> {
        let rules: Self = serde_saphyr::from_str(yaml).map_err(|why| Unread(why.to_string()))?;
        match rules.what_is_wrong() {
            Some(why) => Err(Unread(why.to_owned())),
            None => Ok(rules),
        }
    }

    fn what_is_wrong(&self) -> Option<&'static str> {
        let rises = &self.rises;
        let numbers = [
            self.least,
            self.least_spread,
            self.flat_part,
            self.unusual.more,
            self.unusual.far_more,
            self.own_numbers.more,
            self.moves_again.more_than,
            rises.times,
        ];
        if numbers
            .iter()
            .any(|number| !number.is_finite() || *number < 0.0)
        {
            return Some("each number is 0 or more");
        }
        if self.least_spread == 0.0 {
            return Some("least_spread is above 0");
        }
        if self.unusual.far_more < self.unusual.more {
            return Some("far_more is not below more");
        }
        if rises.short_days == 0 || rises.days_in_a_row == 0 || rises.long_days < rises.short_days {
            return Some("a rise needs a day, and its long time holds the short one");
        }
        None
    }
}
