// SPDX-License-Identifier: Apache-2.0
//! Every rule answers as the old function did.

use ever_pinler_golden_cases::{GoldenError, cases, check, check_refusals};
use ever_pinler_host_rules as hosts;

#[test]
fn the_host_of_a_site() -> Result<(), GoldenError> {
    check(cases!("host-rules/bare-host"), |(host,): (String,)| {
        hosts::bare_host(&host)
    })?;
    check(cases!("host-rules/site-host"), |(address,): (String,)| {
        hosts::site_host(&address)
    })?;
    check_refusals(cases!("host-rules/project-host"), |(domain,): (String,)| {
        hosts::project_host(&domain)
    })
}

#[test]
fn what_belongs_to_a_site() -> Result<(), GoldenError> {
    check(
        cases!("host-rules/belongs-to-site"),
        |(host, site): (String, String)| hosts::belongs_to_site(&host, &site),
    )?;
    check(
        cases!("host-rules/on-site"),
        |(address, site): (String, String)| hosts::on_site(&address, &site),
    )?;
    check(
        cases!("host-rules/blocked-by"),
        |(host, blocked): (String, Vec<String>)| {
            hosts::blocked_by(&host, &blocked).map(str::to_owned)
        },
    )
}

#[test]
fn competitors() -> Result<(), GoldenError> {
    check(cases!("host-rules/competitor-host"), |(text,): (String,)| {
        hosts::competitor_host(&text)
    })?;
    check(
        cases!("host-rules/unique-competitors"),
        |(list,): (Vec<String>,)| hosts::unique_competitors(&list),
    )
}

#[test]
fn one_address_per_page() -> Result<(), GoldenError> {
    check(cases!("host-rules/page-address"), |(text,): (String,)| {
        hosts::page_address(&text)
    })?;
    check(
        cases!("host-rules/imported-address"),
        |(line,): (String,)| hosts::imported_address(&line),
    )?;
    check(
        cases!("host-rules/is-site-address"),
        |(address,): (String,)| hosts::is_site_address(&address),
    )
}

#[test]
fn what_a_listing_links() -> Result<(), GoldenError> {
    check_refusals(
        cases!("host-rules/website-address"),
        |(address,): (String,)| hosts::website_address(&address),
    )?;
    check(
        cases!("host-rules/points-at"),
        |(link, places): (String, Vec<String>)| hosts::points_at(&link, &places),
    )
}
