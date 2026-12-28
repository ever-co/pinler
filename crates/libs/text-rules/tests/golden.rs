// SPDX-License-Identifier: Apache-2.0
//! Every rule answers as the old function did.

use ever_pinler_golden_cases::{GoldenError, cases, check};
use ever_pinler_text_rules::{address, length, passages, words};
use serde_json::json;

#[test]
fn words_and_keys() -> Result<(), GoldenError> {
    check(cases!("text-rules/words"), |(text,): (String,)| {
        words::words(&text)
    })?;
    check(cases!("text-rules/text-key"), |(text,): (String,)| {
        words::text_key(&text)
    })?;
    check(cases!("text-rules/heading"), |(text,): (String,)| {
        words::heading_key(&text)
    })
}

#[test]
fn slugs() -> Result<(), GoldenError> {
    check(cases!("text-rules/slug"), |(text,): (String,)| {
        words::slug(&text)
    })?;
    check(
        cases!("text-rules/destination-slug"),
        |(text,): (String,)| words::destination_slug(&text),
    )
}

#[test]
fn names_in_a_text() -> Result<(), GoldenError> {
    check(
        cases!("text-rules/mentions"),
        |(text, term): (String, String)| words::mentions(&text, &term),
    )?;
    check(
        cases!("text-rules/first-mention"),
        |(text, terms): (String, Vec<String>)| {
            words::first_mention(&text, &terms).map(str::to_owned)
        },
    )?;
    check(
        cases!("text-rules/listing-mention"),
        |(text, term): (String, String)| words::names_address(&text, &term),
    )
}

#[test]
fn quotes_links_and_figures() -> Result<(), GoldenError> {
    check(cases!("text-rules/quoted-passages"), |(text,): (String,)| {
        json!(passages::quoted_passages(&text))
    })?;
    check(cases!("text-rules/links-in-text"), |(text,): (String,)| {
        json!(passages::links_in_text(&text))
    })?;
    check(
        cases!("text-rules/says-number"),
        |(text, number): (String, String)| passages::says_number(&text, &number),
    )
}

#[test]
fn addresses_of_a_request() -> Result<(), GoldenError> {
    check(
        cases!("text-rules/email-in-request"),
        |(text,): (String,)| address::is_email(&text),
    )?;
    check(
        cases!("text-rules/domain-in-request"),
        |(text,): (String,)| address::is_domain_name(&text),
    )?;
    check(
        cases!("text-rules/web-address-in-request"),
        |(text, protocols): (String, Vec<String>)| {
            let protocols: Vec<&str> = protocols.iter().map(String::as_str).collect();
            address::is_web_address(&text, &protocols)
        },
    )
}

#[test]
fn addresses_of_a_page() -> Result<(), GoldenError> {
    check(cases!("text-rules/email-on-page"), |(text,): (String,)| {
        address::page_email(&text)
    })?;
    check(cases!("text-rules/email-of-role"), |(text,): (String,)| {
        address::is_role_email(&text)
    })
}

#[test]
fn lengths() -> Result<(), GoldenError> {
    check(
        cases!("text-rules/length"),
        |(text,): (String,)| json!({ "inRequest": length::characters(&text), "units": length::utf16_units(&text) }),
    )
}
