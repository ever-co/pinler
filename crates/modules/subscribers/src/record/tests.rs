// SPDX-License-Identifier: Apache-2.0
//! What is kept of a visit, and what is not.

use super::*;

#[test]
fn of_a_page_only_the_place_is_kept() {
    let both = |host: &str, path: &str| (Some(host.to_owned()), Some(path.to_owned()));
    let cases = [
        ("https://acme.example/news", both("acme.example", "/news")),
        (" https://acme.example ", both("acme.example", "/")),
        (
            "https://acme.example/news?mail=ines@acme.example#top",
            both("acme.example", "/news"),
        ),
        (
            "https://acme.example/u/ines@acme.example",
            (Some("acme.example".to_owned()), None),
        ),
        (
            "https://acme.example/u/ines%40acme.example",
            (Some("acme.example".to_owned()), None),
        ),
        ("mailto:ines@acme.example", (None, None)),
        ("/news", (None, None)),
        ("", (None, None)),
    ];
    for (page, expected) in cases {
        assert_eq!(place_of(page), expected, "{page}");
    }
    let long = format!("https://acme.example/{}", "a".repeat(PATH_LENGTH));
    let (_, path) = place_of(&long);
    assert_eq!(path.map(|path| path.len()), Some(PATH_LENGTH));
}

#[test]
fn the_page_before_is_a_host() {
    let cases = [
        ("directory.example", Some("directory.example")),
        ("Directory.example", Some("directory.example")),
        (
            "https://directory.example/list?q=ines",
            Some("directory.example"),
        ),
        ("", None),
        ("two words", None),
    ];
    for (text, expected) in cases {
        assert_eq!(host_of(text).as_deref(), expected, "{text}");
    }
}

#[test]
fn a_mark_that_holds_a_person_is_left_out() {
    let marks = [
        ("source", "march-news"),
        ("campaign", " Spring sale "),
        ("content", "ines@acme.example"),
        ("term", ""),
        ("a name with spaces", "x"),
    ];
    let marks = marks.map(|(name, value)| (name.to_owned(), value.to_owned()));
    let kept = marks_of(&BTreeMap::from(marks));
    let kept: Vec<(&str, &str)> = kept
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        kept,
        [("campaign", "Spring sale"), ("source", "march-news")]
    );
}

#[test]
fn a_text_is_cut_and_never_empty() {
    assert_eq!(words("  too many mails  ", 8).as_deref(), Some("too many"));
    assert_eq!(words("too many", 4).as_deref(), Some("too"));
    assert_eq!(words("a\0b", 8).as_deref(), Some("ab"));
    assert_eq!(words(" \n ", 8), None);
}
