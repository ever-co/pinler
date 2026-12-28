// SPDX-License-Identifier: Apache-2.0
//! Why a channel did not take an alert.
//!
//! An error of [`AlertSink::deliver`](crate::AlertSink::deliver) carries one of [`codes`]. A malformed event is never
//! worth another try; the others are, unless the channel said the alert will never go through.

/// The codes of a failed delivery or of settings that do not hold.
pub mod codes {
    /// The bytes and the event disagree, or the event is no alert a channel can read. Nothing went out.
    pub const MALFORMED: &str = "malformed_event";
    /// The caller stopped waiting before anything was sent.
    pub const DEADLINE_PASSED: &str = "deadline_passed";
    /// The other end is busy and asked for a later try. When it said how long to wait, the error carries the seconds.
    pub const BUSY: &str = "busy";
    /// The other end did not answer in time.
    pub const NO_ANSWER: &str = "no_answer";
    /// The other end refused the alert, and will refuse it again.
    pub const REFUSED: &str = "refused";
    /// The settings of the channel do not hold. Nothing goes out until the operator changes them.
    pub const SETTINGS: &str = "settings";
}

/// How long a channel has to deliver one alert.
pub const ANSWER_SECONDS: u64 = 10;

/// The event is not one a channel can read.
pub const MALFORMED: &str = "The research alert event is malformed.";
