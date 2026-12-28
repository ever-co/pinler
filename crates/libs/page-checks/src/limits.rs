// SPDX-License-Identifier: Apache-2.0
//! The most one check may use.

use std::time::Duration;

use ever_pinler_page_reader::Limits;

/// A check of one page.
pub(crate) const PAGE: Limits = of(40, 320, 12_000_000);
/// A check of several pages of a site.
pub(crate) const SITE: Limits = of(75, 420, 30_000_000);
/// A check of the sitemaps of a site.
pub(crate) const SITEMAPS: Limits = of(40, 30, 40_000_000);

const fn of(seconds: u64, requests: u32, bytes: u64) -> Limits {
    Limits {
        time: Duration::from_secs(seconds),
        requests,
        bytes,
    }
}
