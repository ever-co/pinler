// SPDX-License-Identifier: Apache-2.0
//! A score as a list of reasons: rules that a person can read, points that fade, and lines that add up to the number.
//!
//! This is the only place that computes a score. The page, a try-out, the count of every night and the export call it,
//! so they show the same.
//!
//! ```
//! use std::collections::BTreeMap;
//!
//! use ever_pinler_point_rules::{Happening, Known, Rules, count};
//! use time::macros::date;
//!
//! let rules = Rules::read("
//! score: interest
//! about: people
//! rules:
//!   - did: forms.filled-in
//!     points: 40
//!     half_in: 30 days
//! ").unwrap();
//! let known = Known {
//!     did: vec![Happening {
//!         did: "forms.filled-in".to_owned(),
//!         with: BTreeMap::new(),
//!         on: date!(2027 - 03 - 01),
//!         times: 1,
//!     }],
//!     ..Known::default()
//! };
//! assert_eq!(count(&rules, &known, date!(2027 - 03 - 03)).unwrap().value(), 38);
//! assert_eq!(count(&rules, &known, date!(2027 - 03 - 31)).unwrap().value(), 20);
//! assert_eq!(count(&rules, &known, date!(2027 - 02 - 28)), None);
//! ```

mod count;
mod known;
mod never;
mod read;
mod rules;
mod score;
mod words;
mod write;

pub use count::count;
pub use known::{Fact, FactValue, Happening, Known};
pub use never::Never;
pub use read::{Refused, Wrong};
pub use rules::{About, HalfIn, Rule, Rules, Test, When};
pub use score::{Line, Score};
pub use words::{People, Words};

/// The most rules of a score.
pub const MOST_RULES: usize = 30;
/// Points go from minus this to this.
pub const MOST_POINTS: i32 = 100;
/// What happened longer ago than this many days does not count, and a fact that is older counts half.
pub const DAYS_THAT_COUNT: i64 = 365;
