// SPDX-License-Identifier: Apache-2.0
//! Pairs of pages with what is right beside each, and pages with a part that changes at every look.

#![allow(clippy::expect_used, reason = "a test stops at a pair it cannot read")]

use std::time::{Duration, Instant};

use ever_pinler_text_difference::{Changed, Looks, Part, difference};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    name: String,
    before: String,
    after: String,
    went: Vec<String>,
    came: Vec<String>,
    /// From, to, and the words of both that are others.
    changed: Vec<[String; 4]>,
    stayed: usize,
}

#[test]
fn the_pairs_say_what_went_came_and_changed() {
    let pairs: Vec<Pair> = serde_json::from_str(include_str!("pairs.json")).expect("the pairs");
    for pair in pairs {
        let found = difference(&pair.before, &pair.after, &[]);
        let name = &pair.name;
        assert_eq!(found.went, pair.went, "{name}");
        assert_eq!(found.came, pair.came, "{name}");
        let changed: Vec<[&str; 4]> = found
            .changed
            .iter()
            .map(|line| [line.from, line.to, line.words().0, line.words().1])
            .collect();
        assert_eq!(changed, pair.changed, "{name}");
        assert_eq!(found.stayed, pair.stayed, "{name}");
        let is_none = pair.went.is_empty() && pair.came.is_empty() && pair.changed.is_empty();
        assert_eq!(found.is_none(), is_none, "{name}");
        assert_eq!(found.parts.is_empty(), is_none, "{name}");

        let back = difference(&pair.after, &pair.before, &[]);
        assert_eq!(
            (back.went.len(), back.came.len()),
            (pair.came.len(), pair.went.len()),
            "{name}"
        );
        assert_eq!(back.changed.len(), pair.changed.len(), "{name}");
    }
}

/// Looks at pages one after the other. Gives for each look how many changes it told and which parts were noticed. What is
/// noticed is left out from then on.
fn watch(pages: &[String]) -> Vec<(usize, usize)> {
    let mut looks = Looks::default();
    let mut leave_out: Vec<Part> = Vec::new();
    let mut told = Vec::new();
    for pair in pages.windows(2) {
        let found = difference(&pair[0], &pair[1], &leave_out);
        let noticed = looks.look(&found);
        told.push((
            found.went.len() + found.came.len() + found.changed.len(),
            noticed.len(),
        ));
        leave_out.extend(noticed);

        let stored = serde_json::to_string(&looks).expect("text");
        assert_eq!(
            serde_json::from_str::<Looks>(&stored).expect("the same"),
            looks
        );
    }
    told
}

#[test]
fn a_clock_is_noticed_at_the_third_look_and_then_left_out() {
    let clock = |time: &str| format!("Forno\nIt is {time} in Porto\nSmall\n49 €\nLarge\n99 €");
    let times = ["8:01", "9:14", "10:59", "11:00", "23:41", "0:03"];
    let pages: Vec<String> = times.iter().map(|time| clock(time)).collect();
    assert_eq!(watch(&pages), [(1, 0), (1, 1), (0, 0), (0, 0), (0, 0)]);

    // The price is still told, though both have a number.
    let mut pages = pages;
    pages[4] = pages[4].replace("49 €", "59 €");
    pages[5] = pages[5].replace("49 €", "59 €");
    assert_eq!(watch(&pages), [(1, 0), (1, 1), (0, 0), (1, 0), (0, 0)]);
}

#[test]
fn a_sentence_of_the_day_is_noticed_by_its_place() {
    let sentences = [
        "Bread is patience",
        "Warm hands",
        "No oven is alike",
        "Salt last",
        "Ask your nose",
    ];
    let pages: Vec<String> = sentences
        .iter()
        .map(|sentence| format!("Forno\nThought of the day\n{sentence}\nPrices\n49 €"))
        .collect();
    assert_eq!(watch(&pages), [(2, 0), (2, 1), (0, 0), (0, 0)]);

    let at_the_end: Vec<String> = sentences
        .iter()
        .map(|sentence| format!("Forno\n{sentence}"))
        .collect();
    assert_eq!(watch(&at_the_end), [(2, 0), (2, 1), (0, 0), (0, 0)]);
}

#[test]
fn a_part_that_rests_for_a_look_starts_again() {
    let pages = [
        "a\n1 of 9",
        "a\n2 of 9",
        "a\n2 of 9",
        "a\n3 of 9",
        "a\n4 of 9",
        "a\n5 of 9",
    ];
    let pages = pages.map(str::to_owned);
    assert_eq!(watch(&pages), [(1, 0), (0, 0), (1, 0), (1, 1), (0, 0)]);
}

#[test]
fn a_price_is_one_number_with_its_currency() {
    let price = |from: &str, to: &str| {
        let found = difference(from, to, &[]);
        let price = found.changed.first().and_then(Changed::price);
        price.map(|(from, to)| format!("{from} | {to}"))
    };
    let prices = [
        ("49 € a month", "59 € a month", "49 € | 59 €"),
        (
            "Small: 1.200,50 EUR",
            "Small: 999 EUR",
            "1.200,50 EUR | 999 EUR",
        ),
        ("from $49/mo now", "from $59/mo now", "$49/mo | $59/mo"),
        ("only 49€ today", "only 59€ today", "49€ | 59€"),
        ("CHF 49", "CHF 59", "CHF 49 | CHF 59"),
    ];
    for (from, to, right) in prices {
        assert_eq!(price(from, to).as_deref(), Some(right), "{from}");
    }
    for (from, to) in [
        ("12 bakers", "13 bakers"),
        ("save 10 %", "save 20 %"),
        ("49 € a month", "59 € a year"),
        ("49 €", "free"),
    ] {
        assert_eq!(price(from, to), None, "{from}");
    }
}

#[test]
fn what_is_left_out_leaves_the_rest() {
    let clock = Part::Line {
        below: Some("Forno".to_owned()),
        says: "It is #".to_owned(),
    };
    let before = "Forno\nIt is 9:00\nOpen\nIt is 9:00";
    let after = "Forno\nIt is 9:05\nOpen\nIt is 9:05";
    let found = difference(before, after, std::slice::from_ref(&clock));
    let below_open = Changed {
        from: "It is 9:00",
        to: "It is 9:05",
    };
    assert_eq!((found.changed, found.stayed), (vec![below_open], 2));

    let between = |below: Option<&str>, above: Option<&str>| Part::Between {
        below: below.map(str::to_owned),
        above: above.map(str::to_owned),
    };
    assert_eq!(clock.lines(after), ["It is 9:05"]);
    assert_eq!(between(Some("Open"), None).lines(after), ["It is 9:05"]);
    assert_eq!(between(Some("Closed"), None).lines(after), [""; 0]);
    let told = |part: Part| difference("a\nb\nc", "a\nx\ny\nc", &[part]).is_none();
    assert!(told(between(Some("a"), Some("c"))));
    assert!(told(between(None, Some("c"))));
    assert!(told(between(Some("a"), None)));
    assert!(told(between(None, None)));
    // A line that is not there any more leaves nothing out.
    assert!(!told(between(Some("z"), Some("c"))));
    assert!(!told(between(Some("a"), Some("z"))));
}

/// A name for each number, without a digit.
fn letters(number: usize) -> String {
    let digits = number.to_string();
    digits
        .bytes()
        .map(|digit| char::from(digit - b'0' + b'a'))
        .collect()
}

#[test]
fn hard_pages_are_read_in_a_short_time() {
    let mut seed = 9_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).expect("a number") % below
    };
    let pieces = [
        "\n", " ", "a", "é", "\u{a0}", "1", ",", ".", ":", "€", "49 €", "\u{2028}", "\r\n", "²",
        "٣", "#", "oven",
    ];
    for _ in 0..5_000 {
        let mut page = || {
            (0..next(40))
                .map(|_| pieces[next(pieces.len())])
                .collect::<String>()
        };
        let (before, after) = (page(), page());
        let found = difference(&before, &after, &[]);
        assert!(difference(&before, &before, &[]).is_none());
        let leave_out: Vec<Part> = found.parts.iter().cloned().collect();
        let less = difference(&before, &after, &leave_out);
        assert!(less.stayed <= found.stayed);
        for line in &found.changed {
            let (from, to) = line.words();
            assert!(line.from.contains(from) && line.to.contains(to) && from != to);
        }
    }

    let start = Instant::now();
    let many = |word: &str| {
        (0..60_000)
            .map(|line| format!("{word}{line}x{line}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let (before, after) = (many("a"), many("b"));
    let found = difference(&before, &after, &[]);
    assert_eq!((found.went.len(), found.came.len()), (60_000, 60_000));
    // A table in which every number is another one at each look, and each row has a name of its own.
    let table = |look: usize| {
        let row = |line: usize| format!("{} {}", letters(line), line * look);
        (0..60_000).map(row).collect::<Vec<_>>().join("\n")
    };
    let (first, second, third) = (table(1), table(2), table(3));
    let mut looks = Looks::default();
    looks.look(&difference(&first, &second, &[]));
    let noticed = looks.look(&difference(&second, &third, &[]));
    assert_eq!(noticed.len(), 59_999);
    assert!(difference(&second, &third, &noticed).is_none());
    // Few lines that are very long.
    let long = |word: &str| {
        let line = |line| format!("{word}{line} {}", "word ".repeat(5_000));
        (0..190).map(line).collect::<Vec<_>>().join("\n")
    };
    let (before, after) = (long("a"), long("b"));
    assert_eq!(difference(&before, &after, &[]).went.len(), 190);
    let one = "word ".repeat(200_000);
    let other = format!("{one}more");
    assert_eq!(difference(&one, &other, &[]).changed.len(), 1);
    assert_eq!(
        difference(&"1".repeat(1_000_000), &("1.".repeat(500_000) + "1"), &[])
            .changed
            .len(),
        1
    );
    assert!(start.elapsed() < Duration::from_secs(60));
}
