// SPDX-License-Identifier: Apache-2.0
//! Two to four texts against each other: how many people it takes, which text did better, and the sentence for it.
//!
//! The number of people is fixed before the start, and the result is looked at once, at the end. Looking every day and
//! stopping at a good moment often names a winner where there is none, so [`verdict`] says "too early" until each text
//! has its people and the last mail is two days old. What it says after that has to be kept by the caller: people who
//! click later do not change a result.
//!
//! Two versions of a page work the same way: what counts is how often each was filled in of the times it was shown, and
//! nobody is waited for.
//!
//! ```
//! use ever_pinler_text_comparison::{Comparison, Counted, Letter, Sent, State, Text, people_needed, verdict};
//! use time::macros::datetime;
//!
//! assert_eq!(people_needed(0.03, 0.06, 2), Some(746));
//!
//! let comparison = Comparison {
//!     counted: Counted::Clicked,
//!     planned: 750,
//!     texts: vec![Text { people: 800, did: 24 }, Text { people: 800, did: 49 }],
//!     sent: Some(Sent {
//!         first: datetime!(2027-03-01 09:00 UTC),
//!         last: datetime!(2027-03-01 10:00 UTC),
//!     }),
//!     is_stopped: false,
//! };
//! let verdict = verdict(&comparison, datetime!(2027-03-04 09:00 UTC)).unwrap();
//! assert!(matches!(verdict.state(), State::Better { text: Letter::B, .. }));
//! assert_eq!(
//!     verdict.words(),
//!     "B did better. 49 of 800 people clicked in B, 24 of 800 in A. If both were equally good, a gap this wide would \
//!      come up in fewer than 1 of 100 comparisons.",
//! );
//! ```

mod chance;
mod people;
#[cfg(feature = "testing")]
pub mod testing;
mod verdict;
mod words;

pub use people::people_needed;
pub use verdict::{Comparison, Counted, Letter, Sent, State, Text, Verdict, Wrong, verdict};

/// The least and the most texts of one comparison.
const TEXTS: std::ops::RangeInclusive<usize> = 2..=4;

/// How many pairs so many texts make. Each pair gives chance one more try.
fn pairs(texts: usize) -> usize {
    texts * texts.saturating_sub(1) / 2
}
