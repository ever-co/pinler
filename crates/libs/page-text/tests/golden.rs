// SPDX-License-Identifier: Apache-2.0
//! Every page reads as it did for the old functions.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_page_text::{contact_points, text_lines, visible_text};
use ever_pinler_text_rules::address::is_role_email;

#[test]
fn a_page_shows_how_to_reach_whoever_runs_it_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/contact-points"),
        |(html, page): (String, String)| contact_points(&html, &page),
    )
}

#[test]
fn a_shared_mailbox_is_told_from_a_person_as_before() -> Result<(), GoldenError> {
    check(
        cases!("mentions/is-role-address"),
        |(address,): (String,)| is_role_email(&address),
    )
}

#[test]
fn a_page_shows_the_text_a_reader_sees_as_before() -> Result<(), GoldenError> {
    check(cases!("mentions/visible-text"), |(html,): (String,)| {
        visible_text(&html)
    })
}

#[test]
fn a_text_has_the_lines_it_had_before() -> Result<(), GoldenError> {
    check(cases!("mentions/text-lines"), |(text,): (String,)| {
        text_lines(&text)
    })
}
