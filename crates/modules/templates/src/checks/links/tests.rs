// SPDX-License-Identifier: Apache-2.0
//! Which pages of a text are tried, and what is said about their answers.

use ever_pinler_test_utils::TEST_NOW;
use serde_json::{Value, json};

use super::*;
use crate::tables::kinds::{StoredKind, StoredPurpose};
use crate::tables::link::WhyNot;

fn text(blocks: &[Value]) -> TemplateText {
    let body = json!({ "v": "1", "blocks": blocks });
    let text = json!({ "subject": [], "preview": [], "body": body });
    serde_json::from_value(text).expect("a text")
}

fn button(to: &Value) -> Value {
    json!({ "content": { "button": { "line": [{ "words": { "text": "Go" } }], "to": to } } })
}

fn to(address: &str) -> Value {
    json!({ "address": { "address": address } })
}

fn found_in(blocks: &[Value]) -> Vec<(String, Vec<String>)> {
    let addresses = addresses_in(blocks).into_iter();
    addresses.map(|one| (one.page, one.places)).collect()
}

fn addresses_in(blocks: &[Value]) -> Vec<Address> {
    addresses(LinkRules::built_in().expect("the file"), &text(blocks))
}

#[test]
fn only_written_pages_are_tried_each_once_with_examples_for_values() {
    let with_a_name = json!({ "address": {
        "address": "https://slotwise.test/start?from=mail#top",
        "values": [{ "name": "name", "field": "contact.first_name" }],
    } });
    let picture = json!({ "content": { "picture": {
        "picture": "00000000-0000-0000-0000-000000000005",
        "words": "Two people",
        "to": to("https://slotwise.test"),
    } } });
    let blocks = [
        button(&to("https://slotwise.test")),
        button(&json!({ "given": "links.confirm" })),
        button(&json!({ "given": "links.unsubscribe" })),
        button(&to("mailto:sam@slotwise.test")),
        button(&to("http://slotwise.test/old")),
        button(&with_a_name),
        picture,
    ];
    let example = example("contact.first_name");
    let expected = [
        (
            "https://slotwise.test/".to_owned(),
            vec!["blocks.1".to_owned(), "blocks.7".to_owned()],
        ),
        (
            format!("https://slotwise.test/start?from=mail&name={example}"),
            vec!["blocks.6".to_owned()],
        ),
    ];
    assert_eq!(found_in(&blocks), expected);
}

fn answered(address: &Address, state: LinkState, status: Option<i32>) -> link::Model {
    link::Model {
        workspace_id: uuid::Uuid::from_u128(1),
        project_id: uuid::Uuid::from_u128(2),
        address_key: address.key.clone(),
        address: address.page.clone(),
        asked_at: TEST_NOW,
        try_id: uuid::Uuid::from_u128(3),
        later_at: None,
        state: Some(state),
        status,
        why_not: (state == LinkState::NotReached).then_some(WhyNot::NoAnswer),
        led_to: None,
        tried_at: Some(TEST_NOW),
    }
}

#[test]
fn a_page_that_is_gone_is_named_at_each_place_and_one_nobody_knows_is_not() {
    let gone = "https://slotwise.test/gone";
    let away = "https://nobody.test/";
    let blocks = [
        gone,
        away,
        "https://slotwise.test/closed",
        gone,
        "https://slotwise.test/",
    ];
    let blocks = blocks.map(|address| button(&to(address)));
    let addresses = addresses_in(&blocks);
    let states = [
        (LinkState::Gone, Some(404)),
        (LinkState::NotReached, None),
        (LinkState::Unclear, Some(403)),
        (LinkState::Works, Some(200)),
    ];
    let known: Known = addresses
        .iter()
        .zip(states)
        .map(|(one, (state, status))| (one.key.clone(), answered(one, state, status)))
        .collect();
    let about = About {
        kind: StoredKind::EMail,
        purpose: StoredPurpose::Marketing,
        language: "en",
    };
    let book = Book::built_in().expect("the rules");
    let findings = found(book, &about, &addresses, &known);
    let said: Vec<(&str, &str, Option<&str>, bool)> = findings
        .iter()
        .map(|one| (&*one.rule, &*one.says, one.place.as_deref(), one.holds))
        .collect();
    let is_gone = "https://slotwise.test/gone answered 404 at 09:00 UTC on 2 March 2026.";
    let is_away = "https://nobody.test/ did not answer at 09:00 UTC on 2 March 2026.";
    let expected = [
        ("link-is-gone", is_gone, Some("blocks.1"), false),
        ("link-is-gone", is_gone, Some("blocks.4"), false),
        ("link-not-reached", is_away, Some("blocks.2"), false),
    ];
    assert_eq!(said, expected);
    let nothing = found(book, &about, &addresses, &Known::new());
    assert_eq!(nothing, Vec::<Finding>::new(), "nobody tried them");
}

#[test]
fn a_try_without_an_answer_ends() {
    let address = &addresses_in(&[button(&to("https://slotwise.test"))])[0];
    let mut link = answered(address, LinkState::Works, Some(200));
    assert_eq!(Stands::of(&link, TEST_NOW), Stands::Over);
    link.asked_at = TEST_NOW + Duration::hours(1);
    let after = |link: &link::Model, minutes| {
        let now = link.asked_at + Duration::minutes(minutes);
        Stands::of(link, now)
    };
    assert_eq!(after(&link, 10), Stands::Now);
    assert_eq!(after(&link, 11), Stands::Over);
    let later = link.asked_at + Duration::minutes(40);
    link.later_at = Some(later);
    assert_eq!(after(&link, 11), Stands::Later(later));
    assert_eq!(after(&link, 40), Stands::Now);
    assert_eq!(after(&link, 51), Stands::Over);
}
