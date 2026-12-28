// SPDX-License-Identifier: Apache-2.0
//! What the channels of chat services share.
//!
//! A chat service that is asked too often says how many seconds to wait. A delivery has ten seconds, so a channel waits
//! once, and only for [`SHORT_WAIT_SECONDS`] or less; a longer wait goes to the worker with the failure. What a
//! failure says goes to the log. It never holds the address or the key of the service: those let whoever reads them
//! post into the chat.

use std::time::Duration;

use ever_pinler_alert_sink_api::failure::codes;
use ever_pinler_core::contract::CallError;
use ever_pinler_plugin_api::outbound::{OutboundError, Reason};
use serde_json::Value;

/// The longest wait a channel sits out within one delivery.
pub const SHORT_WAIT_SECONDS: u64 = 3;

/// The status of a service that is asked too often.
const TOO_MANY: u16 = 429;

/// What a chat service answered when it did not take the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The status.
    pub status: u16,
    /// The seconds it asks to wait, where it says so.
    pub wait_seconds: Option<u64>,
    /// Its own words, already without anything secret.
    pub reason: Option<String>,
}

impl Refusal {
    /// How long to wait before the one other try within this delivery, for a service that asked for a short wait. None
    /// when it did not, or when the caller stops waiting before that.
    #[must_use]
    pub fn short_wait(&self, left: Duration) -> Option<Duration> {
        let asked = self.wait_seconds.filter(|_| self.status == TOO_MANY)?;
        let wait = Duration::from_secs(asked);
        (asked <= SHORT_WAIT_SECONDS && wait < left).then_some(wait)
    }

    /// The failure of the delivery. A busy service and one with a fault of its own are worth a later try, a busy one
    /// after the wait it asks for; a service that refuses the message will refuse it again.
    #[must_use]
    pub fn failed(&self, service: &str) -> CallError {
        if self.status == TOO_MANY {
            let busy = format!("{service} rate limited the research alert");
            return match self.wait_seconds {
                Some(seconds) => {
                    let log = format!("{busy}, retry after {seconds} seconds.");
                    CallError::retry(codes::BUSY, log).wait(seconds)
                }
                None => CallError::retry(codes::BUSY, format!("{busy}.")),
            };
        }
        let reason = self.reason.as_deref().unwrap_or_default();
        let colon = if reason.is_empty() { "" } else { ": " };
        let log = format!(
            "{service} refused the research alert with HTTP {}{colon}{reason}.",
            self.status
        );
        match self.status {
            200..=299 | 408 | 500..=599 => CallError::retry(codes::BUSY, log),
            _ => CallError::permanent(codes::REFUSED, log),
        }
    }
}

/// No answer came. Of the error only its kind is told, because its own words name the host. A request has what is left of
/// the delivery as its time, so one that takes too long is the end of the delivery.
#[must_use]
pub fn unreachable(service: &str, error: &OutboundError) -> CallError {
    let why = serde_json::to_value(error.reason);
    let why = why
        .ok()
        .as_ref()
        .and_then(Value::as_str)
        .map(|word| format!(" ({word})"));
    let log = format!("{service} could not be reached{}.", why.unwrap_or_default());
    match error.reason {
        Reason::TimedOut => too_late(),
        Reason::HostNotGranted | Reason::AddressNotPublic => CallError::halt(codes::SETTINGS, log),
        _ => CallError::retry(codes::NO_ANSWER, log),
    }
}

/// The caller stopped waiting before the alert was sent.
#[must_use]
pub fn too_late() -> CallError {
    CallError::retry(
        codes::DEADLINE_PASSED,
        "The deadline of the delivery passed.",
    )
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::Failure;

    use super::*;

    const LEFT: Duration = Duration::from_secs(10);

    fn refusal(status: u16, wait_seconds: Option<u64>) -> Refusal {
        Refusal {
            status,
            wait_seconds,
            reason: None,
        }
    }

    #[test]
    fn only_a_short_wait_a_busy_service_asks_for_is_sat_out() {
        let three = Some(Duration::from_secs(3));
        assert_eq!(refusal(429, Some(3)).short_wait(LEFT), three);
        assert_eq!(refusal(429, Some(0)).short_wait(LEFT), Some(Duration::ZERO));
        assert_eq!(refusal(429, Some(4)).short_wait(LEFT), None);
        assert_eq!(refusal(429, None).short_wait(LEFT), None);
        assert_eq!(refusal(503, Some(1)).short_wait(LEFT), None);
        let too_late = refusal(429, Some(3)).short_wait(Duration::from_secs(3));
        assert_eq!(too_late, None, "the caller is gone by then");
    }

    #[test]
    fn a_failure_says_whether_another_try_makes_sense() {
        let kind = |status| refusal(status, None).failed("The chat").kind;
        for status in [200, 408, 429, 500, 502] {
            assert_eq!(kind(status), Failure::Retry, "{status}");
        }
        for status in [301, 400, 401, 403, 404, 410] {
            assert_eq!(kind(status), Failure::Permanent, "{status}");
        }
    }

    #[test]
    fn the_wait_a_busy_service_asks_for_goes_along() {
        let asked = |status, seconds| refusal(status, seconds).failed("The chat").wait_seconds;
        assert_eq!(asked(429, Some(60)), Some(60));
        assert_eq!(asked(429, None), None);
        assert_eq!(asked(503, Some(60)), None);
    }

    #[test]
    fn a_service_that_does_not_answer_is_told_without_its_address() {
        let error = OutboundError::new(Reason::NameNotFound, "hooks.chat.example has no address");
        let failed = unreachable("The chat", &error);
        assert_eq!(
            failed.log,
            "The chat could not be reached (name_not_found)."
        );
        assert_eq!(failed.kind, Failure::Retry);
        let slow = OutboundError::new(Reason::TimedOut, "hooks.chat.example is slow");
        assert_eq!(unreachable("The chat", &slow), too_late());
        let refused = OutboundError::new(Reason::HostNotGranted, "hooks.chat.example");
        assert_eq!(unreachable("The chat", &refused).kind, Failure::Halt);
    }
}
