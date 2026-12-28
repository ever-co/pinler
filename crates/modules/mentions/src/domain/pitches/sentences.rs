// SPDX-License-Identifier: Apache-2.0
//! What a person reads about pitches, where more than one place says it.

/// The line of the footer that says how to hear no more, until the person writes another.
pub(crate) const DEFAULT_OPT_OUT: &str =
    "If you would rather not hear from me about this, reply and I will not write again.";

/// Pinler and agents write nothing in answer to such a reply.
pub(crate) const NEEDS_YOU: &str =
    "This reply asks for something only you can decide. Answer it yourself from your mail app.";
/// An answer without a reply.
pub(crate) const NO_REPLY_YET: &str =
    "Paste their reply in the thread first, so the answer has something to answer.";
/// A pitch for a page nobody chose.
pub(crate) const SHORTLIST_FIRST: &str =
    "Shortlist this prospect first. Pitches go only to pages you chose.";
/// Another save came first.
pub(crate) const STALE: &str = "The pitch changed meanwhile. Read it again.";
/// The approval was for another text.
pub(crate) const REAPPROVE: &str =
    "The pitch changed after it was approved. Read it again and approve what you read.";

/// A write that nobody saw end, so the model may have been paid.
pub(crate) const INTERRUPTED: &str =
    "Writing was interrupted. Check the model usage on your account before asking again.";
/// A write that failed without a sentence of its own.
pub(crate) const UNEXPECTED: &str = "Pinler could not finish this pitch. Try again.";
/// A waiting write whose pitch was approved.
pub(crate) const APPROVED_BEFORE_WRITING: &str =
    "The pitch was approved before writing started, so nothing was written.";
/// A waiting write whose pitch was skipped.
pub(crate) const SKIPPED_BEFORE_WRITING: &str =
    "The pitch was skipped before writing started, so nothing was written.";
