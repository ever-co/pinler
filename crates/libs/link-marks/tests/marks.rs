// SPDX-License-Identifier: Apache-2.0
//! Marks written, read and refused. The cases were worked out by hand and stand in the files beside this one.

#![allow(clippy::expect_used, reason = "a test stops at a case it cannot read")]

use ever_pinler_link_marks::{
    LONGEST_LINK, LONGEST_MARK, Mark, Marks, Refused, close_to, mark_from, mark_link, names_person,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

const SITES: [&str; 2] = ["acme.example", "https://www.other-acme.example/shop"];
const PAGE: &str = "https://acme.example/a";

#[derive(Deserialize)]
struct Link {
    name: String,
    address: String,
    marks: Marks,
    expected: String,
}

#[derive(Deserialize)]
struct Read {
    name: String,
    address: String,
    marks: Marks,
}

#[derive(Deserialize)]
struct Holds {
    mark: String,
    holds: bool,
}

#[derive(Deserialize)]
struct Close {
    word: String,
    used: Vec<String>,
    expected: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    mark: Option<String>,
}

fn cases<T: DeserializeOwned>(text: &str) -> Vec<T> {
    serde_json::from_str(text).expect("the cases")
}

fn from(source: &str) -> Marks {
    Marks {
        source: Some(source.to_owned()),
        ..Marks::default()
    }
}

#[test]
fn a_link_keeps_everything_else_and_is_marked_once() {
    for link in cases::<Link>(include_str!("links.json")) {
        let marked = mark_link(&link.address, &link.marks, &SITES).expect(&link.name);
        assert_eq!(marked, link.expected, "{}", link.name);
        let again = mark_link(&marked, &link.marks, &SITES);
        assert_eq!(again.as_ref(), Ok(&marked), "{}", link.name);
        let other = mark_link(&marked, &from("other"), &SITES).expect(&link.name);
        assert_eq!(other == marked, !link.marks.is_empty(), "{}", link.name);
    }
}

#[test]
fn marks_are_read_from_whole_addresses_and_from_paths() {
    for read in cases::<Read>(include_str!("read.json")) {
        assert_eq!(Marks::read(&read.address), read.marks, "{}", read.name);
    }
    let long = format!("/?utm_source=a&b={}", "c".repeat(100_000));
    assert_eq!(Marks::read(&long), Marks::default());
}

#[test]
fn a_mark_never_holds_a_person() {
    for Holds { mark, holds } in cases::<Holds>(include_str!("persons.json")) {
        assert_eq!(names_person(&mark), holds, "{mark}");
        for place in Mark::ALL {
            let address = format!("{PAGE}?{}={mark}", place.name());
            let is_read = Marks::read(&address).get(place).is_some();
            assert!(!(holds && is_read), "{address}");
        }
        let marks = Marks {
            campaign: Some(mark.clone()),
            ..from("newsletter")
        };
        let marked = mark_link(PAGE, &marks, &SITES);
        if holds {
            assert_eq!(marked, Err(Refused::Person(Mark::Campaign)), "{mark}");
        } else {
            assert_eq!(Marks::read(&marked.expect(&mark)).source, marks.source);
        }
    }
    let sentence = Refused::Person(Mark::Term).to_string();
    assert_eq!(
        sentence,
        "A mark tells where a link stands, never who follows it."
    );
}

#[test]
fn only_pages_of_the_own_sites_are_marked() {
    for other in [
        "https://example.com/a",
        "https://acme.example.com/a",
        "https://not-acme.example/a",
        "https://example/a",
        "https://203.0.113.9/a",
    ] {
        let refused = mark_link(other, &from("press"), &SITES).expect_err(other);
        assert_eq!(refused, Refused::NotYourSite("acme.example".to_owned()));
        assert_eq!(
            refused.to_string(),
            "This link leads to another site, so nobody can count who arrives. Choose a page of acme.example."
        );
    }
    for none in [
        "",
        "/a",
        "acme.example/a",
        "mailto:ana@example.com",
        "javascript:alert(1)",
        "ftp://acme.example/a",
        "https://",
        "https://ana:secret@acme.example/a",
        "https://acme.example@example.com/a",
        "https://acme.example/a\r\nBcc: x",
        "https://acme.example/\ta",
    ] {
        assert_eq!(
            mark_link(none, &from("press"), &SITES),
            Err(Refused::NoPage),
            "{none}"
        );
    }
    let second = "https://other-acme.example/a";
    assert!(mark_link(second, &from("press"), &SITES).is_ok());
    let umlaut = "https://xn--mnchen-3ya.example/a";
    assert!(mark_link(umlaut, &from("press"), &["münchen.example"]).is_ok());
    for none in [&[][..], &["", " ", "::"]] {
        let refused = mark_link(PAGE, &from("press"), none);
        assert!(matches!(refused, Err(Refused::NotYourSite(_))), "{none:?}");
    }
}

#[test]
fn a_mark_and_a_link_have_a_limit() {
    let longest = "ä".repeat(LONGEST_MARK);
    assert!(mark_link(PAGE, &from(&longest), &SITES).is_ok());
    assert_eq!(
        mark_link(PAGE, &from(&format!("{longest}ä")), &SITES),
        Err(Refused::MarkTooLong(Mark::Source))
    );

    let mark = "?utm_source=press";
    let page = format!(
        "{PAGE}{}",
        "b".repeat(LONGEST_LINK - PAGE.len() - mark.len())
    );
    let marked = mark_link(&page, &from("press"), &SITES).expect("the longest link");
    assert_eq!(marked.len(), LONGEST_LINK);
    let refused = mark_link(&format!("{page}b"), &from("press"), &SITES);
    assert_eq!(refused, Err(Refused::LinkTooLong));
    assert_eq!(
        Refused::LinkTooLong.to_string(),
        "With its marks this address is longer than 2000 characters."
    );
}

#[test]
fn a_word_is_told_that_is_close_to_a_used_one() {
    for case in cases::<Close>(include_str!("close.json")) {
        let used: Vec<&str> = case.used.iter().map(String::as_str).collect();
        let found = close_to(&case.word, &used);
        assert_eq!(found, case.expected.as_deref(), "{}", case.word);
    }
}

#[test]
fn a_name_becomes_a_mark() {
    for Named { name, mark } in cases::<Named>(include_str!("names.json")) {
        let found = mark_from(&name);
        assert_eq!(found, mark, "{name}");
        assert!(found.is_none_or(|mark| mark.chars().count() <= LONGEST_MARK));
    }
}

/// Whatever an address looks like, its own signs stay, the marks can be read again and a second time changes nothing.
#[test]
fn ten_thousand_addresses_keep_their_signs() {
    let mut seed = 5_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    let pieces = [
        "a", "/", "?", "&", "=", "#", "%", "%20", "+", ";", "é", "[", "]", ":", "utm", "_source",
        ".", " ", "\"", "\\", "1", "~", "|", "%c3%a9", "x=1",
    ];
    let values = [
        "press",
        "a b",
        "é&=?#",
        "50%",
        "spring-2027",
        "春",
        "+1",
        "a/b",
    ];
    for _ in 0..10_000 {
        let rest: String = (0..next(12)).map(|_| pieces[next(pieces.len())]).collect();
        let address = format!("https://acme.example/{rest}");
        let address = address.trim();
        let marks = Marks {
            source: Some(values[next(values.len())].to_owned()),
            content: Some(values[next(values.len())].to_owned()),
            ..Marks::default()
        };
        let marked = mark_link(address, &marks, &SITES).expect(address);
        assert_eq!(mark_link(&marked, &marks, &SITES).as_ref(), Ok(&marked));
        if marked == address {
            continue;
        }
        assert_eq!(Marks::read(&marked), marks, "{marked}");
        let (page, fragment) = address.split_at(address.find('#').unwrap_or(address.len()));
        let written = marked
            .strip_prefix(page)
            .and_then(|rest| rest.strip_suffix(fragment));
        let written = written.expect("the signs of the address");
        let first = written.trim_start_matches(['?', '&']);
        assert!(first.starts_with("utm_source="), "{marked}");
        assert!(written.len() - first.len() <= 1, "{marked}");
    }
}
