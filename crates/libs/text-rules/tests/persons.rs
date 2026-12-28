// SPDX-License-Identifier: Apache-2.0
//! 300 made-up posts in three languages, each with a mark around what has to go: `[n:a name]`, `[h:a handle]`, `[a:an
//! address]` and `[p:a number of a phone]`.

#![allow(clippy::expect_used, reason = "a test stops at a post it cannot read")]

use std::time::{Duration, Instant};

use ever_pinler_text_rules::persons::without_persons;

const POSTS: [(&str, &str); 3] = [
    ("en", include_str!("persons/en.txt")),
    ("de", include_str!("persons/de.txt")),
    ("es", include_str!("persons/es.txt")),
];

/// Names that stay: rare ones in the middle of a sentence. A better rule makes this list shorter.
const MISSED: [&str; 4] = [
    "Bartholomew Ng",
    "Eckehard Nüssli",
    "Balthasar Imhof",
    "Casimiro Uribarri",
];

/// The post, the post without persons, and what had to go.
fn unmarked(post: &str) -> (String, String, Vec<&str>) {
    let (mut whole, mut right, mut persons) = (String::new(), String::new(), Vec::new());
    let mut rest = post;
    while let Some((before, after)) = rest.split_once('[') {
        let (mark, after) = after.split_once(']').expect("the end of a mark");
        let (_, person) = mark.split_once(':').expect("a kind");
        whole.extend([before, person]);
        right.extend([before, "\u{2026}"]);
        persons.push(person);
        rest = after;
    }
    whole.push_str(rest);
    right.push_str(rest);
    (whole, right, persons)
}

#[test]
fn three_hundred_posts_lose_their_persons() {
    let mut missed = Vec::new();
    let mut wrong = Vec::new();
    for (language, posts) in POSTS {
        assert_eq!(posts.lines().count(), 100, "{language}");
        for post in posts.lines() {
            let (whole, right, persons) = unmarked(post);
            let left = without_persons(&whole, &[]);
            let stays = |person: &&&str| left.contains(**person);
            let kept: Vec<&str> = persons.iter().filter(stays).copied().collect();
            if kept.is_empty() && left != right {
                wrong.push(format!("{language}: {left}\n   not: {right}"));
            }
            missed.extend(kept);
            assert_eq!(without_persons(&left, &[]), left, "a second time");
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(missed, MISSED);
}

#[test]
fn a_name_that_the_source_told_goes_wherever_it_stands() {
    let cases = [
        (
            "Kasimira Obuya bakes. Obuya wrote it.",
            "Kasimira Obuya",
            "\u{2026} bakes. \u{2026} wrote it.",
        ),
        ("ask kasimira obuya", "Kasimira Obuya", "ask \u{2026}"),
        (
            "breadhead77 was here, and bread is here",
            "breadhead77",
            "\u{2026} was here, and bread is here",
        ),
        ("made by crust_and_co", "crust_and_co", "made by \u{2026}"),
        (
            "Will you come? Asks Will Turner",
            "Will Turner",
            "Will you come? Asks \u{2026}",
        ),
        ("Bo knows", "Bo", "Bo knows"),
        ("Nobody", "", "Nobody"),
    ];
    for (text, known, right) in cases {
        assert_eq!(without_persons(text, &[known]), right, "{text}");
    }
}

#[test]
fn names_are_followed_as_far_as_they_go() {
    let cases = [
        ("Ask Emma van der Berg about it.", "Ask \u{2026} about it."),
        (
            "Anna B. Weber is here. Weber bakes.",
            "\u{2026} is here. \u{2026} bakes.",
        ),
        ("EMMA CLARKE PLEASE", "\u{2026}"),
        ("Emma PLEASE answer", "\u{2026} PLEASE answer"),
        (
            "It works.\n\u{2014} Zebedee",
            "It works.\n\u{2014} \u{2026}",
        ),
        (
            "It works.\n- Large, 49 \u{20ac}",
            "It works.\n- Large, 49 \u{20ac}",
        ),
        (
            "Best regards\nZebedee Crumb\nMill Bakery",
            "Best regards\n\u{2026}\nMill Bakery",
        ),
        ("Thanks, Forno works again", "Thanks, Forno works again"),
        ("Ich liebe Rondo", "Ich liebe Rondo"),
        ("Hello World", "Hello World"),
        (
            "Will it bake? In May, with Grace, I hope.",
            "Will it bake? In May, with Grace, I hope.",
        ),
        ("I'm Will, hello", "I'm \u{2026}, hello"),
    ];
    for (text, right) in cases {
        assert_eq!(without_persons(text, &[]), right, "{text}");
    }
}

#[test]
fn numbers_that_are_no_phones_and_signs_that_are_no_addresses_stay() {
    let stays = [
        "2027-03-04, 04.03.2027 and 04/03/27",
        "192.168.10.12 and 10.0.0.1:8080",
        "1,204,000 or 1.204.000 or 123.456.789 or 100 000 000",
        "978-3-16-148410-0",
        "0.0001234567",
        "order 1234567890",
        "npm install @ovens/control and issue#1234",
        "3 @ 49 \u{20ac}, @ 9:00",
        "https://ovens.example/docs/in-depth?page=2#start",
        "github.com/ovens/control and https://ovens.example/user-guide",
        "C#2024 is new",
        "The Large Way 12",
    ];
    for text in stays {
        assert_eq!(without_persons(text, &[]), text);
    }
    let goes = [
        "anna@example.com",
        "<anna.b+x@mail.example.org>",
        "@anna@social.example",
        "anna[at]example.com",
        "anna at example dot com",
        "+4930 23125-104",
        "0049 30 23125 104",
        "(+49) 30 23125104",
        "555-0187",
        "555.010.0144",
        "Musterstr. 5b",
        "221 Old Mill Road",
    ];
    for text in goes {
        let left = without_persons(text, &[]);
        assert!(!left.contains(char::is_alphanumeric), "{text} is {left}");
    }
    let of_links = [
        (
            "https://people.example/@anna/posts",
            "https://people.example/\u{2026}/posts",
        ),
        ("https://x.example/~anna/", "https://x.example/\u{2026}/"),
        ("(www.x.example/in/anna-b)", "(www.x.example/in/\u{2026})"),
        ("github.com/anna-b", "github.com/\u{2026}"),
        (
            "https://a.example/?m=anna@example.com&x=1",
            "https://a.example/?m=\u{2026}&x=1",
        ),
        (
            "Mail:anna@example.com,tom@example.com",
            "Mail:\u{2026},\u{2026}",
        ),
    ];
    for (text, right) in of_links {
        assert_eq!(without_persons(text, &[]), right);
    }
}

#[test]
fn any_text_is_read_in_a_short_time() {
    let mut seed = 5_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    let pieces = [
        " ",
        "\n",
        ".",
        ",",
        ": ",
        "@",
        "/u/",
        "u/",
        "#1234",
        "+",
        "(",
        ")",
        "00",
        "555",
        "-",
        "4",
        "Anna",
        "Weber",
        "von",
        "de",
        "Dr",
        "Mr. ",
        "Hi ",
        "Thanks",
        "\u{301}",
        "\u{e9}",
        "\u{df}",
        "'s",
        "\u{2019}",
        "\u{1f35e}",
        "at",
        "dot",
        "(at)",
        "://",
        "in/",
        "Calle",
        "Mill",
        "Lane",
        "14",
        "\u{a0}",
        "\u{ff20}",
        "I",
        "\u{130}",
        "\u{2014}",
    ];
    for _ in 0..20_000 {
        let text: String = (0..next(16)).map(|_| pieces[next(pieces.len())]).collect();
        let known = pieces[next(pieces.len())];
        let left = without_persons(&text, &[known]);
        assert!(left.len() <= text.len() * 3);
    }

    for piece in [
        "Anna ",
        "a@",
        "+1 ",
        "((((",
        "555-",
        "Dr. ",
        "van ",
        "at dot ",
        "Calle 1a ",
        "A",
        "\u{2014}\n",
        "/in/",
        "a@b'",
        "1234567;",
        "at anna dot ",
        "Hi Prof. Anna van der ",
        "a.example/in/anna/",
        "# (at) ",
    ] {
        let text = piece.repeat(50_000);
        let start = Instant::now();
        let _ = without_persons(&text, &["Anna Weber", &text]);
        let time = start.elapsed();
        assert!(time < Duration::from_secs(20), "{piece}: {time:?}");
    }
}
