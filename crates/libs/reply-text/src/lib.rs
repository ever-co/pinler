// SPDX-License-Identifier: Apache-2.0
//! What a person wrote in an answer by mail: the own words apart from the signature and the quoted mail, HTML as text,
//! and the day until which somebody is away.
//!
//! Mail programs put a line above the mail they quote. Those of English, German, French, Spanish, Italian and Dutch
//! programs are known here. Nothing is cut where it is not certain, so a reader sees too much rather than too little.
//!
//! ```
//! use ever_pinler_reply_text::Parts;
//!
//! let parts = Parts::of("Yes, please.\n\nOn Fri, 26 Mar 2027 at 09:00, Ana <ana@example.com> wrote:\n> Shall we?\n");
//! assert_eq!(parts.own, "Yes, please.");
//! assert!(parts.quote.starts_with("On Fri"));
//! ```

mod absence;
mod dates;
mod heads;
mod html;
mod parts;

pub use absence::away_until;
pub use html::html_to_text;
pub use parts::Parts;
