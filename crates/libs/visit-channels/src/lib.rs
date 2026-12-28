// SPDX-License-Identifier: Apache-2.0
//! Where a visit came from: Pinler's channel for the words of a source, and the answer engine for its host.
//!
//! ```
//! use ever_pinler_visit_channels::{AnswerEngines, Channel, channel_of};
//!
//! assert_eq!(channel_of("Organic Search"), Channel::OrganicSearch);
//! let engines = AnswerEngines::built_in();
//! assert_eq!(engines.engine_of(Some("https://www.perplexity.ai/search")), Some("perplexity"));
//! ```

mod channels;
mod engines;

pub use channels::{Channel, channel_of, channel_without_words, host_of};
pub use engines::AnswerEngines;
