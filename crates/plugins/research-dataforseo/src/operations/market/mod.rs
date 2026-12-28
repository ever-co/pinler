// SPDX-License-Identifier: Apache-2.0
//! An index of what search engines and assistants answered: which sites they named for a topic, and how often a site was
//! named in each month.

mod findings;
mod question;

use time::Date;
use time::macros::date;

pub(super) use findings::findings;
pub(super) use question::question;

/// The first day the index has answers for.
const FIRST_DAY: Date = date!(2025 - 08 - 01);
/// How many sites are asked for.
const MOST_SITES: usize = 10;

/// What is read from the index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Index {
    /// The sites named for a topic.
    Sources,
    /// How often a site was named, month by month.
    History,
}
