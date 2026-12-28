// SPDX-License-Identifier: Apache-2.0
//! The page that carries the mention: what one look at it means for the thread, and how often it is looked at.

use ever_pinler_destinations::listing::PageState;
use ever_pinler_text_rules::characters::trim;
use time::Duration;

use super::kinds::ThreadState;

/// How many hours pass between two looks at a page, unless the operator says otherwise.
const CHECK_HOURS: f64 = 24.0;
const SECONDS_IN_HOUR: f64 = 3600.0;

/// Where a thread stands after a look at its page.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(serde::Serialize))]
pub(crate) struct Placement {
    pub(crate) state: ThreadState,
    /// What the person reads beside the page when something is wrong.
    pub(crate) problem: Option<String>,
}

/// A page that names the product makes the thread live. A live page that no longer does, or is gone, makes it removed.
/// A page that cannot be read changes nothing: the person looks at it and sets the state by hand.
pub(crate) fn placement(
    state: ThreadState,
    page: PageState,
    names_product: bool,
    product: &str,
) -> Placement {
    let not_there = |problem: String| Placement {
        state: if state == ThreadState::Live {
            ThreadState::Removed
        } else {
            state
        },
        problem: Some(problem),
    };
    match page {
        PageState::Unreadable => Placement {
            state,
            problem: Some(format!(
                "Pinler could not read the page. Open it, and set the state to Live if it names {product}."
            )),
        },
        PageState::Found | PageState::Gone if names_product => Placement {
            state: ThreadState::Live,
            problem: None,
        },
        PageState::Found => not_there(format!("The page does not mention {product}.")),
        PageState::Gone => not_there("The page is gone.".to_owned()),
    }
}

/// How long a page waits for its next look, as `PINLER_PLACEMENT_CHECK_HOURS` says.
pub(crate) fn check_delay(setting: Option<&str>) -> Duration {
    Duration::saturating_seconds_f64(check_hours(setting) * SECONDS_IN_HOUR)
}

/// The hours of the setting: any number above zero, with a fraction too, else the usual ones.
pub(super) fn check_hours(setting: Option<&str>) -> f64 {
    let hours = setting.and_then(number);
    hours
        .filter(|hours| hours.is_finite() && *hours > 0.0)
        .unwrap_or(CHECK_HOURS)
}

/// A number as the old setting was read: decimal, or whole in hexadecimal, octal or binary, with spaces around it.
fn number(text: &str) -> Option<f64> {
    let text = trim(text).to_ascii_lowercase();
    let bases = [("0x", 16), ("0o", 8), ("0b", 2)];
    for (mark, base) in bases {
        if let Some(digits) = text.strip_prefix(mark) {
            let is_plain = digits.bytes().all(|digit| digit.is_ascii_alphanumeric());
            let whole = u32::from_str_radix(digits, base).ok();
            return whole.filter(|_| is_plain).map(f64::from);
        }
    }
    let is_decimal = |byte: u8| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'+' | b'-');
    text.bytes()
        .all(is_decimal)
        .then(|| text.parse().ok())
        .flatten()
}
