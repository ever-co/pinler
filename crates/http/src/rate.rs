// SPDX-License-Identifier: Apache-2.0
//! How often one caller may call. The counters live in this process: a limit that must hold across several servers is
//! counted in the database by the module that needs it.

use std::collections::{BTreeMap, HashMap};
use std::str::FromStr;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::clock::Clock;
use ever_pinler_core::principal::CallerKind;
use ever_pinler_core::problem::Problem;
use time::{Duration, OffsetDateTime};

use crate::answer::{ApiError, ApiResult};
use crate::policy::RateClass;

/// How many counters are kept at least before the ended ones are thrown away.
const MANY: usize = 20_000;

/// So many calls in so much time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Allowance {
    /// How many.
    pub calls: u32,
    /// In how long.
    pub window: Duration,
}

impl FromStr for Allowance {
    type Err = String;

    /// Reads `100/10`: 100 calls in 10 seconds.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wrong =
            || "it must be a number of calls and a number of seconds, as in 100/10".to_owned();
        let (calls, seconds) = text.split_once('/').ok_or_else(wrong)?;
        let calls: u32 = calls.trim().parse().map_err(|_| wrong())?;
        let seconds: u32 = seconds.trim().parse().map_err(|_| wrong())?;
        if calls == 0 || seconds == 0 {
            return Err(wrong());
        }
        Ok(Self {
            calls,
            window: Duration::seconds(seconds.into()),
        })
    }
}

/// What a class allows: so much to everybody, and to some kinds of caller something else. Without an allowance there is
/// no limit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClassLimits {
    everybody: Option<Allowance>,
    kinds: BTreeMap<CallerKind, Allowance>,
}

impl ClassLimits {
    /// These limits, where the operator said something, and the usual ones for the rest. A limit for everybody takes the
    /// place of all the usual ones. A limit for one kind of caller changes that kind alone.
    #[must_use]
    pub fn or_usual(self, usual: Self) -> Self {
        if self.everybody.is_some() {
            return self;
        }
        let mut limits = usual;
        limits.kinds.extend(self.kinds);
        limits
    }

    fn of(&self, kind: Option<CallerKind>) -> Option<Allowance> {
        let own = kind.and_then(|kind| self.kinds.get(&kind));
        own.copied().or(self.everybody)
    }
}

impl FromStr for ClassLimits {
    type Err = String;

    /// Reads `100/10, integration_key=20/10`: 20 calls in 10 seconds for an integration key, 100 for everybody else.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let mut limits = Self::default();
        for entry in text.split(',').map(str::trim) {
            let Some((kind, allowance)) = entry.split_once('=') else {
                limits.everybody = Some(entry.parse()?);
                continue;
            };
            let name = serde_json::Value::from(kind.trim());
            let kind = serde_json::from_value(name)
                .map_err(|_| format!("{} is no kind of caller", kind.trim()))?;
            limits.kinds.insert(kind, allowance.parse()?);
        }
        Ok(limits)
    }
}

struct Window {
    calls: u32,
    ends: OffsetDateTime,
}

#[derive(Default)]
struct Windows {
    by_caller: HashMap<(RateClass, String), Window>,
    /// How many counters there may be before the ended ones are looked for.
    look_at: usize,
}

impl Windows {
    /// Throws the ended counters away once there are twice as many as were left the last time. So a crowd of callers
    /// whose windows still run does not make every single call look at all of them.
    fn tidy(&mut self, now: OffsetDateTime) {
        if self.by_caller.len() < self.look_at.max(MANY) {
            return;
        }
        self.by_caller.retain(|_, window| window.ends > now);
        self.look_at = self.by_caller.len() * 2;
    }
}

/// The limits of a server with their counters.
pub struct RateLimits {
    classes: HashMap<RateClass, ClassLimits>,
    clock: Arc<dyn Clock>,
    windows: Mutex<Windows>,
}

impl RateLimits {
    /// With these limits.
    #[must_use]
    pub fn new(classes: HashMap<RateClass, ClassLimits>, clock: Arc<dyn Clock>) -> Self {
        Self {
            classes,
            clock,
            windows: Mutex::default(),
        }
    }

    /// Counts one call of `caller`, or says how long to wait. `kind` is absent where nobody is signed in.
    pub fn take(&self, class: RateClass, kind: Option<CallerKind>, caller: &str) -> ApiResult<()> {
        let limits = self.classes.get(&class);
        let Some(allowance) = limits.and_then(|limits| limits.of(kind)) else {
            return Ok(());
        };
        let now = self.clock.now();
        let mut windows = self.windows.lock().unwrap_or_else(PoisonError::into_inner);
        windows.tidy(now);
        let key = (class, caller.to_owned());
        let window = windows.by_caller.entry(key).or_insert(Window {
            calls: 0,
            ends: now + allowance.window,
        });
        if window.ends <= now {
            window.calls = 0;
            window.ends = now + allowance.window;
        }
        if window.calls >= allowance.calls {
            return Err(too_many(window.ends - now));
        }
        window.calls += 1;
        Ok(())
    }
}

impl std::fmt::Debug for RateLimits {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("RateLimits")
            .field(&self.classes)
            .finish()
    }
}

fn too_many(wait: Duration) -> ApiError {
    let seconds = wait.unsigned_abs().as_millis().div_ceil(1000).max(1);
    let seconds = u64::try_from(seconds).unwrap_or(u64::MAX);
    let unit = if seconds == 1 { "second" } else { "seconds" };
    let message = format!("Too many requests. Try again in {seconds} {unit}.");
    let problem = Problem::new(429, "too_many_requests", message);
    ApiError::from(problem).retry_after(seconds)
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::clock::FixedClock;

    use super::*;

    #[test]
    fn a_caller_waits_for_the_next_window_and_nobody_else_does() {
        let clock = Arc::new(FixedClock::at(OffsetDateTime::UNIX_EPOCH));
        let allowed = "2/10".parse().expect("limits");
        let classes = HashMap::from([(RateClass::Attempt, allowed)]);
        let limits = RateLimits::new(classes, clock.clone());
        let take = |caller| limits.take(RateClass::Attempt, None, caller);

        assert!(take("one").is_ok());
        clock.advance(Duration::milliseconds(3500));
        assert!(take("one").is_ok());
        let refused = take("one").expect_err("the third");
        assert_eq!(refused.problem.status, 429);
        assert_eq!(refused.retry_after, Some(7));
        assert_eq!(
            refused.problem.message,
            "Too many requests. Try again in 7 seconds."
        );
        assert!(take("other").is_ok());
        assert!(limits.take(RateClass::Standard, None, "one").is_ok());

        clock.advance(Duration::seconds(7));
        assert!(take("one").is_ok());
    }

    #[test]
    fn a_kind_of_caller_may_have_a_limit_of_its_own() {
        let limits: ClassLimits = "100/10, integration_key=20/10".parse().expect("limits");
        let calls = |kind| limits.of(kind).map(|one| one.calls);
        assert_eq!(calls(Some(CallerKind::IntegrationKey)), Some(20));
        assert_eq!(calls(Some(CallerKind::Account)), Some(100));
        assert_eq!(calls(None), Some(100));
        let assistants: ClassLimits = "100/10, assistant=5/10".parse().expect("limits");
        let run = assistants.of(Some(CallerKind::Assistant));
        assert_eq!(run.map(|one| one.calls), Some(5));
        let keys_only: ClassLimits = "integration_key=20/10".parse().expect("limits");
        assert_eq!(keys_only.of(None), None);
    }

    #[test]
    fn what_the_operator_does_not_name_keeps_its_usual_limit() {
        let usual = || -> ClassLimits { "100/10, operator_key=500/10".parse().expect("limits") };
        let calls = |said: &str| {
            let said: ClassLimits = said.parse().expect("limits");
            let limits = said.or_usual(usual());
            let kinds = [
                None,
                Some(CallerKind::OperatorKey),
                Some(CallerKind::IntegrationKey),
            ];
            kinds.map(|kind| limits.of(kind).map(|one| one.calls))
        };
        assert_eq!(
            calls("integration_key=7/10"),
            [Some(100), Some(500), Some(7)]
        );
        assert_eq!(calls("9/10"), [Some(9), Some(9), Some(9)]);
    }

    #[test]
    fn a_crowd_of_callers_is_counted_and_forgotten() {
        let clock = Arc::new(FixedClock::at(OffsetDateTime::UNIX_EPOCH));
        let classes = HashMap::from([(RateClass::Standard, "1/10".parse().expect("limits"))]);
        let limits = RateLimits::new(classes, clock.clone());
        let kept = || limits.windows.lock().expect("the counters").by_caller.len();
        for caller in 0..=MANY {
            let caller = caller.to_string();
            assert!(limits.take(RateClass::Standard, None, &caller).is_ok());
        }
        assert_eq!(kept(), MANY + 1, "a window that still runs is kept");
        assert!(limits.take(RateClass::Standard, None, "0").is_err());
        assert_eq!(
            limits.windows.lock().expect("the counters").look_at,
            2 * MANY
        );
        clock.advance(Duration::seconds(10));
        for caller in 0..=MANY {
            let caller = format!("later {caller}");
            assert!(limits.take(RateClass::Standard, None, &caller).is_ok());
        }
        assert!(kept() <= MANY + 1, "the ended ones are gone: {}", kept());
    }

    #[test]
    fn a_limit_is_calls_in_seconds() {
        for wrong in ["100", "0/10", "10/0", "ten/10", "10/10/10", "", "robot=1/1"] {
            assert!(wrong.parse::<ClassLimits>().is_err(), "{wrong}");
        }
    }
}
