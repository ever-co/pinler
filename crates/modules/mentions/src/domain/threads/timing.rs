// SPDX-License-Identifier: Apache-2.0
//! When a follow-up is due, and when a thread has waited long enough. The caller gives the time.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Iso8601;
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, UtcOffset};
use utoipa::ToSchema;

use super::kinds::ThreadState;

const DAYS: &str = "Wait between 2 and 30 days before a follow-up.";
const LIMIT: &str = "Send 0, 1 or 2 follow-ups at most.";

/// How long a project waits before a follow-up, and how many it sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct FollowUpSettings {
    /// Days without an answer before a follow-up is due.
    #[schema(minimum = 2, maximum = 30, extensions(("x-message" = json!(DAYS))))]
    pub(crate) days: u32,
    /// The most follow-ups a thread gets. 0 turns them off.
    #[schema(minimum = 0, maximum = 2, extensions(("x-message" = json!(LIMIT))))]
    pub(crate) limit: u32,
}

impl FollowUpSettings {
    /// The settings of a project that saved none.
    pub(crate) const DEFAULT: Self = Self { days: 5, limit: 2 };
    /// The days a person can choose.
    pub(crate) const DAYS: RangeInclusive<u32> = 2..=30;
    /// How many follow-ups a person can choose.
    pub(crate) const LIMITS: RangeInclusive<u32> = 0..=2;

    fn delay(self) -> Duration {
        Duration::days(i64::from(self.days))
    }
}

/// What the timing of a thread depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThreadTiming {
    pub(crate) state: ThreadState,
    pub(crate) follow_ups_sent: u32,
    /// When we wrote last.
    pub(crate) last_outgoing_at: Option<OffsetDateTime>,
}

impl ThreadTiming {
    /// When we wrote last, while the thread waits for them.
    fn waiting_since(&self) -> Option<OffsetDateTime> {
        self.last_outgoing_at
            .filter(|_| self.state == ThreadState::Sent)
    }

    /// Whether every follow-up went out.
    pub(crate) fn is_at_limit(&self, settings: FollowUpSettings) -> bool {
        self.follow_ups_sent >= settings.limit
    }

    /// When the next follow-up may go out, or nothing when none is due in this state or the limit was reached.
    pub(crate) fn follow_up_due_at(&self, settings: FollowUpSettings) -> Option<OffsetDateTime> {
        let since = self
            .waiting_since()
            .filter(|_| !self.is_at_limit(settings))?;
        Some(since.saturating_add(settings.delay()))
    }

    /// Whether a follow-up may go out now.
    pub(crate) fn is_follow_up_due(&self, settings: FollowUpSettings, now: OffsetDateTime) -> bool {
        self.follow_up_due_at(settings)
            .is_some_and(|due| due <= now)
    }

    /// After the last follow-up and one more delay, a thread reads as not answered. The person or an agent records it.
    pub(crate) fn reads_as_no_answer(
        &self,
        settings: FollowUpSettings,
        now: OffsetDateTime,
    ) -> bool {
        let since = self.waiting_since().filter(|_| self.is_at_limit(settings));
        since.is_some_and(|since| since.saturating_add(settings.delay()) <= now)
    }
}

/// A thread that waits since this moment or longer is due a follow-up.
pub(crate) fn follow_up_cutoff(settings: FollowUpSettings, now: OffsetDateTime) -> OffsetDateTime {
    now.saturating_sub(settings.delay())
}

/// Whether a reply is as new as the last message of its thread. An older one that is pasted late is kept, and changes
/// nothing about who wrote last.
pub(crate) fn is_latest(
    last_outgoing_at: Option<OffsetDateTime>,
    last_incoming_at: Option<OffsetDateTime>,
    received_at: OffsetDateTime,
) -> bool {
    let times = [last_outgoing_at, last_incoming_at];
    times.into_iter().flatten().all(|time| time <= received_at)
}

/// The later of two moments, of which the first may be missing.
pub(crate) fn later(known: Option<OffsetDateTime>, next: OffsetDateTime) -> OffsetDateTime {
    known.map_or(next, |known| known.max(next))
}

/// The day of a moment in UTC, such as `2026-12-07`.
pub(crate) fn day(moment: OffsetDateTime) -> String {
    moment.to_offset(UtcOffset::UTC).date().to_string()
}

/// A moment that says its time zone, so nobody has to guess it.
pub(crate) fn zoned_moment_of(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Iso8601::DEFAULT).ok()
}

/// A moment as a person or an agent writes it in the forms of ISO 8601, with a `T` or a space before the time. One
/// without a time zone is in UTC, and a day alone begins at midnight.
pub(crate) fn moment_of(text: &str) -> Option<OffsetDateTime> {
    let text = &text.replacen(' ', "T", 1);
    let zoned = zoned_moment_of(text);
    let local = || PrimitiveDateTime::parse(text, &Iso8601::DEFAULT).ok();
    let day = || Date::parse(text, &Iso8601::DEFAULT).ok();
    zoned
        .or_else(|| local().map(PrimitiveDateTime::assume_utc))
        .or_else(|| day().map(|day| day.midnight().assume_utc()))
}
