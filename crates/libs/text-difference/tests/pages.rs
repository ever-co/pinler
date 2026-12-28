// SPDX-License-Identifier: Apache-2.0
//! The looks at made-up pages of the module of signals, with what is right for the last one.

#![allow(clippy::expect_used, reason = "a test stops at a page it cannot read")]

use ever_pinler_text_difference::{Changed, Looks, difference};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    name: String,
    why: String,
    /// The lines of each look, or nothing when the page was gone.
    looks: Vec<Option<Vec<String>>>,
    says: Option<String>,
    went: Vec<String>,
    came: Vec<String>,
    price: Option<Price>,
    each_time: Vec<String>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Price {
    was: String,
    now: String,
}

fn sorted(mut lines: Vec<&str>) -> Vec<&str> {
    lines.sort_unstable();
    lines
}

fn check(page: &Page) {
    let what = format!("{}: {}", page.name, page.why);
    let mut looks = Looks::default();
    let mut texts: Vec<String> = Vec::new();
    for lines in page.looks.iter().flatten() {
        let text = lines.join("\n");
        if let Some(before) = texts.last() {
            looks.look(&difference(before, &text, &[]));
        }
        texts.push(text);
    }
    if page.looks.last().is_some_and(Option::is_none) {
        let was_there = page.looks.iter().rev().nth(1).is_some_and(Option::is_some);
        assert_eq!(page.says.as_deref(), was_there.then_some("gone"), "{what}");
        return;
    }
    let [.., before, now] = &texts[..] else {
        assert_eq!(page.says, None, "{what}");
        return;
    };
    let leave_out = looks.each_time();
    let found = difference(before, now, &leave_out);
    let changed = || found.changed.iter();
    let went = found
        .went
        .iter()
        .copied()
        .chain(changed().map(|line| line.from));
    let came = found
        .came
        .iter()
        .copied()
        .chain(changed().map(|line| line.to));
    assert_eq!(
        sorted(went.collect()),
        sorted(page.went.iter().map(String::as_str).collect()),
        "{what}"
    );
    assert_eq!(
        sorted(came.collect()),
        sorted(page.came.iter().map(String::as_str).collect()),
        "{what}"
    );

    let price = changed().find_map(Changed::price).map(|(was, now)| Price {
        was: was.to_owned(),
        now: now.to_owned(),
    });
    let says = if price.is_some() { "price" } else { "changed" };
    let says = (!found.is_none()).then_some(says);
    assert_eq!(price, page.price, "{what}");
    assert_eq!(says, page.says.as_deref(), "{what}");
    let each_time: Vec<&str> = leave_out.iter().flat_map(|part| part.lines(now)).collect();
    assert_eq!(each_time, page.each_time, "{what}");
}

#[test]
fn the_looks_at_the_pages_of_the_signals_say_what_is_right() {
    let pages = include_str!("../../../modules/signals/tests/pages.json");
    let pages: Vec<Page> = serde_json::from_str(pages).expect("the pages");
    assert_eq!(pages.len(), 27);
    pages.iter().for_each(check);
}
