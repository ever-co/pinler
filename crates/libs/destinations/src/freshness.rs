// SPDX-License-Identifier: Apache-2.0
//! When a playbook was last checked, and what a stale one may still do.

use ever_pinler_destination_api::{Automation, Playbook};
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime, PrimitiveDateTime, Time};

/// The day a playbook was read, or nothing for a day that does not exist.
#[must_use]
pub fn day(written: &str) -> Option<Date> {
    let form = format_description!("[year]-[month]-[day]");
    Date::parse(written, form).ok()
}

/// Nobody checked the rules for longer than `staleAfterDays`, or ever.
#[must_use]
pub fn is_stale(playbook: &Playbook, now: OffsetDateTime) -> bool {
    let Some(read) = playbook.verified_at.as_deref().and_then(day) else {
        return true;
    };
    let read = PrimitiveDateTime::new(read, Time::MIDNIGHT).assume_utc();
    let age = now - read;
    age > Duration::days(i64::from(playbook.stale_after_days))
}

/// A stale or unverified playbook is still useful, but only as a prepared entry for the person to check.
#[must_use]
pub fn effective_automation(playbook: &Playbook, now: OffsetDateTime) -> Automation {
    if playbook.automation == Automation::Automatic && is_stale(playbook, now) {
        return Automation::Prepared;
    }
    playbook.automation
}
