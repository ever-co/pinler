// SPDX-License-Identifier: Apache-2.0
//! The pace each service asks for: calls per second, per minute and per day, and calls at once.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use ever_pinler_catalog_api::Pace as Asked;
use time::{Duration, OffsetDateTime};

/// The calls of every service, as far as its pace needs them.
#[derive(Debug, Default)]
pub struct Pace(Mutex<BTreeMap<String, Lane>>);

#[derive(Debug, Default)]
struct Lane {
    started: VecDeque<OffsetDateTime>,
    running: u32,
}

/// A call that runs. When it is dropped, the service has room for another one.
#[derive(Debug)]
pub(crate) struct Running {
    pace: Arc<Pace>,
    service: String,
}

impl Drop for Running {
    fn drop(&mut self) {
        let Ok(mut lanes) = self.pace.0.lock() else {
            return;
        };
        if let Some(lane) = lanes.get_mut(&self.service) {
            lane.running = lane.running.saturating_sub(1);
        }
    }
}

/// How many calls a service takes in a window of time.
type Most = fn(&Asked) -> Option<f64>;

const WINDOWS: [(Duration, Most); 3] = [
    (Duration::SECOND, |asked| asked.per_second),
    (Duration::MINUTE, |asked| asked.per_minute),
    (Duration::DAY, |asked| asked.per_day),
];

impl Pace {
    /// Room for one call of a service now, or the seconds until there is.
    pub(crate) fn start(
        self: &Arc<Self>,
        service: &str,
        asked: Option<&Asked>,
        now: OffsetDateTime,
    ) -> Result<Running, u64> {
        let mut lanes = self.0.lock().map_err(|_| 1_u64)?;
        let lane = lanes.entry(service.to_owned()).or_default();
        let oldest = now - Duration::DAY;
        while lane.started.front().is_some_and(|moment| *moment <= oldest) {
            lane.started.pop_front();
        }
        if let Some(asked) = asked {
            if asked.at_once.is_some_and(|most| lane.running >= most) {
                return Err(1);
            }
            for (window, most) in WINDOWS {
                if let Some(wait) =
                    most(asked).and_then(|most| wait_for(&lane.started, window, most, now))
                {
                    return Err(wait);
                }
            }
        }
        lane.started.push_back(now);
        lane.running += 1;
        Ok(Running {
            pace: Arc::clone(self),
            service: service.to_owned(),
        })
    }
}

/// The whole seconds until a window has room again, or nothing when it has room.
fn wait_for(
    started: &VecDeque<OffsetDateTime>,
    window: Duration,
    most: f64,
    now: OffsetDateTime,
) -> Option<u64> {
    let since = now - window;
    let inside: Vec<&OffsetDateTime> = started.iter().filter(|moment| **moment > since).collect();
    let count = u32::try_from(inside.len()).unwrap_or(u32::MAX);
    if f64::from(count) < most {
        return None;
    }
    let first = inside.first()?;
    let free = **first + window - now;
    let seconds = free.whole_seconds().max(0).unsigned_abs();
    Some(seconds.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(per_second: Option<f64>, at_once: Option<u32>) -> Asked {
        Asked {
            per_second,
            per_minute: None,
            per_day: None,
            at_once,
            note: None,
        }
    }

    #[test]
    fn a_call_above_the_pace_waits_for_its_window() {
        let pace = Arc::new(Pace::default());
        let now = OffsetDateTime::UNIX_EPOCH;
        let asked = asked(Some(2.0), None);
        let first = pace.start("alpha", Some(&asked), now);
        let second = pace.start("alpha", Some(&asked), now);
        assert!(first.is_ok() && second.is_ok());
        assert_eq!(pace.start("alpha", Some(&asked), now).err(), Some(1));
        assert!(pace.start("beta", Some(&asked), now).is_ok());
        assert!(
            pace.start("alpha", Some(&asked), now + Duration::SECOND)
                .is_ok()
        );
    }

    #[test]
    fn calls_at_once_end_when_they_are_dropped() {
        let pace = Arc::new(Pace::default());
        let now = OffsetDateTime::UNIX_EPOCH;
        let asked = asked(None, Some(1));
        let running = pace.start("alpha", Some(&asked), now);
        assert!(running.is_ok());
        assert_eq!(pace.start("alpha", Some(&asked), now).err(), Some(1));
        drop(running);
        assert!(pace.start("alpha", Some(&asked), now).is_ok());
    }
}
