// SPDX-License-Identifier: Apache-2.0
//! The health of a site, from 0 to 100, by a formula anyone can redo:
//!
//! Every HTML page the crawl read counts 1 when no issue of severity error or warning names it, 0.5 when only warnings
//! do, and 0 when an error does. Notices do not count. The health is the mean of these numbers, times 100, rounded to
//! the nearest whole number. A crawl that read no HTML page has no health.

use std::collections::HashMap;

/// The formula, as the API says it.
pub(crate) const FORMULA: &str = "Every HTML page the crawl read counts 1 when no issue of severity error or warning names it, 0.5 when only warnings do, and 0 when an error does. Notices do not count. The health is the mean of these numbers times 100, rounded.";

use ever_pinler_audit_rule_api::Severity;

/// The worst severity of each page, by its address.
#[derive(Debug, Default)]
pub(crate) struct Worst(HashMap<String, Severity>);

impl Worst {
    /// Counts an issue of a page.
    pub(crate) fn add(&mut self, address: &str, severity: Severity) {
        let worst = self.0.entry(address.to_owned()).or_insert(severity);
        *worst = (*worst).min(severity);
    }

    /// The health of the given HTML pages.
    pub(crate) fn health<'a>(&self, pages: impl Iterator<Item = &'a str>) -> Option<i32> {
        let mut count = 0u32;
        let mut sum = 0.0;
        for address in pages {
            count += 1;
            sum += match self.0.get(address) {
                Some(Severity::Error) => 0.0,
                Some(Severity::Warning) => 0.5,
                Some(Severity::Notice) | None => 1.0,
            };
        }
        if count == 0 {
            return None;
        }
        let health = (sum * 100.0 / f64::from(count)).round();
        // The mean of numbers from 0 to 1, times 100, fits.
        #[expect(clippy::cast_possible_truncation, reason = "a number from 0 to 100")]
        Some(health as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_formula_is_the_one_written_above() {
        let mut worst = Worst::default();
        worst.add("/a", Severity::Notice);
        worst.add("/b", Severity::Warning);
        worst.add("/c", Severity::Warning);
        worst.add("/c", Severity::Error);
        let pages = ["/a", "/b", "/c", "/d"];
        // (1 + 0.5 + 0 + 1) / 4 = 0.625
        assert_eq!(worst.health(pages.into_iter()), Some(63));
        assert_eq!(worst.health(std::iter::empty()), None);
    }
}
