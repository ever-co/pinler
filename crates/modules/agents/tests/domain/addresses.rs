// SPDX-License-Identifier: Apache-2.0
//! 80 stored addresses, and what a page of the own site may have in it.

use ever_pinler_mod_agents::domain::addresses::Addresses;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    is: Is,
    wrote: Option<String>,
    answer: Option<Value>,
    asks: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Is {
    Found,
    Changed,
    RunningText,
}

const SITE: &str = "boats.example";

fn unknown(stored: &Stored, holds_people: bool) -> bool {
    let mut addresses = Addresses::of(Some(SITE));
    if let Some(text) = &stored.wrote {
        addresses.person_wrote(text);
    }
    if let Some(answer) = &stored.answer {
        addresses.result(answer, holds_people);
    }
    let input = json!({ "url": stored.asks });
    addresses.asked(&input);
    !addresses.unknown_in(&input).is_empty()
}

#[test]
fn only_an_address_that_was_found_opens() {
    let all: Vec<Stored> = serde_saphyr::from_str(include_str!("addresses.yaml")).unwrap();
    let count = |is| all.iter().filter(|one| one.is == is).count();
    let counts = [Is::Found, Is::Changed, Is::RunningText].map(count);
    assert_eq!(counts, [40, 20, 20]);
    for one in &all {
        assert_eq!(unknown(one, false), one.is != Is::Found, "{one:?}");
        if one.answer.is_some() {
            assert!(
                unknown(one, true),
                "a result about people gives none: {one:?}"
            );
        }
    }
}

#[test]
fn a_page_of_the_own_site_carries_no_words_to_somebody_else() {
    let nothing = Addresses::of(Some("https://www.boats.example/start"));
    let table = [
        ("https://boats.example/prices", true),
        ("https://boats.example/go?to=https://evil.example/", false),
        ("https://boats.example/search?q=anna", false),
        ("https://boats.example/go/https://evil.example/a", false),
        ("https://boats.example//evil.example/a", false),
        ("https://anna@boats.example/", false),
        ("https://boats.example:8443/", false),
        ("https://boats.example.evil.example/", false),
        ("https://evil.example/boats.example", false),
        ("https://evilboats.example/", false),
        ("ftp://boats.example/list", false),
    ];
    for (asked, opens) in table {
        let input = json!({ "urls": [asked] });
        assert_eq!(nothing.unknown_in(&input).is_empty(), opens, "{asked}");
        assert_eq!(nothing.not_of_the_site(&input).is_empty(), opens, "{asked}");
    }

    // A search of the own shop that a person wrote down opens, and it stays a page of the site.
    let mut addresses = nothing;
    addresses
        .person_wrote("Look at https://boats.example/search?q=sails and https://example.org/a.");
    let own = json!({ "url": "https://boats.example/search?q=sails" });
    let other = json!({ "url": "https://example.org/a" });
    assert!(addresses.unknown_in(&own).is_empty() && addresses.unknown_in(&other).is_empty());
    assert_eq!(addresses.not_of_the_site(&own), [] as [String; 0]);
    assert_eq!(addresses.not_of_the_site(&other), ["https://example.org/a"]);
}

#[test]
fn every_address_of_an_input_is_looked_at() {
    let addresses = Addresses::of(Some(SITE));
    let input = json!({
        "url": "https://boats.example/",
        "pages": [{ "from": "evil.example/a" }, { "note": "see https://evil.example/b, then go on" }],
        "days": 7,
        "words": "sails and ropes",
    });
    assert_eq!(
        addresses.unknown_in(&input),
        ["evil.example/a", "https://evil.example/b,"]
    );
}

#[test]
fn a_project_without_a_site_has_no_page_of_its_own() {
    let addresses = Addresses::of(None);
    let input = json!({ "url": "https://boats.example/" });
    assert_eq!(addresses.unknown_in(&input), ["https://boats.example/"]);
}
