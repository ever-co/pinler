// SPDX-License-Identifier: Apache-2.0
//! Contrasts that others have published, shades from a second calculation, and a thousand colours.

#![allow(
    clippy::expect_used,
    reason = "a test stops at a colour it cannot read"
)]

use std::collections::BTreeMap;

use ever_pinler_readable_colour::{Colour, NotAColour, WORDS};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    sources: BTreeMap<String, String>,
    published: Vec<Published>,
    shades: Vec<Shade>,
}

#[derive(Deserialize)]
struct Published {
    colour: String,
    on: String,
    contrast: String,
    source: String,
}

#[derive(Deserialize)]
struct Shade {
    colour: String,
    on: String,
    reads: String,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!("colours.json")).expect("the cases")
}

fn colour(text: &str) -> Colour {
    text.parse().expect(text)
}

#[test]
fn contrasts_are_those_that_were_published() {
    let cases = cases();
    assert_eq!(cases.published.len(), 24);
    for one in &cases.published {
        assert!(cases.sources.contains_key(&one.source), "{}", one.source);
        let digits = one
            .contrast
            .split_once('.')
            .map_or(0, |(_, part)| part.len());
        let published: f64 = one.contrast.parse().expect("a number");
        let found = colour(&one.colour).contrast(colour(&one.on));
        // Some pages round their number and some cut it, so it can be off by one in its last place.
        let last_place = [1.0, 0.1, 0.01][digits];
        assert!(
            (found - published).abs() < last_place,
            "{} on {}: {found}",
            one.colour,
            one.on
        );
        assert!((colour(&one.on).contrast(colour(&one.colour)) - found).abs() < 1e-12);
    }
}

#[test]
fn shades_are_those_of_the_second_calculation() {
    let cases = cases();
    assert_eq!(cases.shades.len(), 22);
    for one in &cases.shades {
        let found = colour(&one.colour).nearest_that_reads_on(colour(&one.on));
        assert_eq!(found.to_string(), one.reads, "{} on {}", one.colour, one.on);
    }
}

/// A row of numbers that looks random and is the same every time.
struct Row(u64);

impl Row {
    fn next(&mut self) -> u8 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        self.0.to_be_bytes()[0]
    }

    fn colour(&mut self) -> Colour {
        Colour::new(self.next(), self.next(), self.next())
    }
}

#[test]
fn a_thousand_colours_can_be_read() {
    let mut row = Row(2027);
    let light = [Colour::WHITE, colour("#F5F5F4")];
    let dark = [Colour::BLACK, colour("#121417")];
    for _ in 0..1000 {
        let main = row.colour();
        assert!(
            main.contrast(main.words_on_it()) >= WORDS,
            "words on {main}"
        );
        for background in light.into_iter().chain(dark).chain([row.colour()]) {
            let link = main.nearest_that_reads_on(background);
            assert!(link.contrast(background) >= WORDS, "{main} on {background}");
            assert_eq!(link.nearest_that_reads_on(background), link);
            if main.contrast(background) >= WORDS {
                assert_eq!(link, main);
            }
        }
    }
}

#[test]
fn a_colour_is_written_in_one_way() {
    assert_eq!(colour("#0d6dff").to_string(), "#0D6DFF");
    assert_eq!(colour("#0D6DFF"), Colour::new(13, 109, 255));
    for text in [
        "", "#", "0D6DFF", "#0D6DF", "#0D6DFF0", "#FFF", "#0D6DFG", "#+1+1+1", " #0D6DFF", "#ÄÄÄ",
        "blue",
    ] {
        assert_eq!(text.parse::<Colour>(), Err(NotAColour), "{text}");
    }
}
