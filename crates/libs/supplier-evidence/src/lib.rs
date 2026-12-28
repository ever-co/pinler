// SPDX-License-Identifier: Apache-2.0
//! What the plugins of research suppliers share.
//!
//! A supplier answers in JSON of its own, and what it says there is not trusted: every value is read with
//! [`values`], every link with [`safe_link`], every time with [`receipt_time`]. The rules that several suppliers need
//! are here once: how a call is made and refused ([`json_object`]), whether a search found nothing
//! ([`found_nothing`]), where a project stands in a list of results
//! ([`rank_result`]), the phrases a search engine suggests ([`suggestions`]), and what an answer says about the brand and
//! its sources ([`analyze_answer`]).
//!
//! A plugin gives its guarded client as a parameter. Nothing here opens a connection of its own.
//!
//! The feature `testing` adds [`testing`], which plays the calls recorded from the old code to a plugin.

mod annotated;
mod answer;
mod citations;
mod country;
mod details;
mod input;
mod links;
mod markdown;
mod moments;
mod outcome;
mod places;
mod project;
mod rank;
mod shown;
pub mod suggestions;
mod surface;
#[cfg(feature = "testing")]
pub mod testing;
pub mod values;
mod wire;

pub use annotated::{Block, Counted, Joined, join_annotated};
pub use answer::{Method, Sample, analyze_answer, project_locale, unreported_locale};
pub use citations::{
    Attached, Attachment, Citation, Passage, Relationship, Source, SourcePassages, citation_url,
    comparison_field, explain_citations, numbered_passages,
};
pub use country::is_country;
pub use details::{Details, observation};
pub use input::{InputCheck, is_blank};
pub use links::{is_search_redirect, safe_link};
pub use moments::{is_moment, receipt_time};
pub use outcome::{found_nothing, names_an_error, supplied_rows};
pub use project::{project_site, project_site_if_any};
pub use rank::{RankPage, rank_result};
pub use surface::{BlockNames, Surface, read_surface};
pub use wire::{
    KEY_CHECK_TIMEOUT_MS, TIMEOUT_MS, already_paid, failed, json_object, key_check, limits,
    read_object, read_value, refused,
};
