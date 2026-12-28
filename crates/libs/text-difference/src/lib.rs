// SPDX-License-Identifier: Apache-2.0
//! Two looks at the text of a page: the lines that went, the lines that came, and those that say something else now.
//!
//! A line that only moved is no change, and neither are other spaces. A part that is different at every look, such as a
//! clock, is noticed at the third one ([`Looks`]) and can be left out from then on.
//!
//! ```
//! use ever_pinler_text_difference::difference;
//!
//! let before = "Prices\nSmall oven\n49 € a month\nCall us";
//! let after = "Prices\nSmall oven\n59 € a month\nCall us\nNow with a stand";
//! let found = difference(before, after, &[]);
//! assert_eq!(found.changed[0].words(), ("49 €", "59 €"));
//! assert_eq!(found.came, ["Now with a stand"]);
//! assert!(found.went.is_empty());
//! ```

mod changed;
mod difference;
mod line;
mod looks;
mod part;

pub use changed::Changed;
pub use difference::{Difference, difference};
pub use looks::Looks;
pub use part::Part;
