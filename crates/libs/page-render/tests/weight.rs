// SPDX-License-Identifier: Apache-2.0
//! The heaviest page there can be within the limits for a form stays light.
#![allow(clippy::expect_used, reason = "a test stops where it fails")]

mod common;

use std::io::Write;

use common::{draw, forms};
use ever_pinler_form_check::{Field, MOST_FIELDS};
use ever_pinler_page_render::Part;
use flate2::Compression;
use flate2::write::GzEncoder;
use serde_json::json;

/// Text, look and script together, compressed. The script has 4 KB of it.
const MOST_BYTES: usize = (60 - 4) * 1024;

fn compressed(page: &str) -> usize {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(page.as_bytes())
        .expect("written into memory");
    encoder.finish().expect("compressed").len()
}

/// Words that do not repeat, so that they weigh as much as real ones.
fn words(from: usize, count: usize) -> String {
    let word = |place: usize| {
        let mut number = place.wrapping_mul(2_654_435_761) % 1_000_003;
        let mut word = String::new();
        while number > 0 {
            let letter = u8::try_from(number % 26).unwrap_or_default();
            word.push(char::from(b'a' + letter));
            number /= 26;
        }
        word
    };
    (from..from + count).map(word).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_page_with_everything_is_light() {
    let made_up = forms();
    let pictures = made_up.pictures();
    let everything = made_up.forms.iter().find(|one| one.name == "everything");
    let mut form = everything.expect("the form").clone();
    form.languages = true;
    let mut fields = Vec::new();
    for place in 0..MOST_FIELDS {
        let choices: Vec<_> = (0..50)
            .map(|number| {
                let label = words(place * 1_000 + number * 4, 3);
                json!({ "id": format!("c{number}"), "label": { "en": label } })
            })
            .collect();
        let label = json!({ "en": words(100_000 + place * 10, 6) });
        let help = json!({ "en": words(200_000 + place * 40, 20) });
        // Eight lists with fifty choices each are more than any form somebody would fill in.
        let field = match place {
            0 => json!({ "id": "country", "kind": "country", "label": label }),
            1..=8 => json!({
                "id": format!("one-{place}"), "kind": "choose-one", "label": label, "help": help, "choices": choices,
            }),
            _ => {
                json!({ "id": format!("text-{place}"), "kind": "long-text", "label": label, "help": help })
            }
        };
        fields.push(serde_json::from_value::<Field>(field).expect("a field"));
    }
    form.fields = fields;
    let mut blocks = Vec::new();
    for place in 0..40 {
        let text = words(300_000 + place * 60, 50);
        blocks.push(json!({ "content": { "text": { "line": [{ "words": { "text": text } }] } } }));
    }
    let text = serde_json::from_value(json!({ "en": { "v": "1", "blocks": blocks } }));
    form.parts.push(Part::Text(text.expect("a text")));
    let bytes = compressed(&draw(&form, &pictures, "en"));
    assert!(bytes <= MOST_BYTES, "{bytes} bytes, at most {MOST_BYTES}");
    let small = made_up
        .forms
        .iter()
        .find(|one| one.name == "ask-us")
        .expect("the form");
    let bytes = compressed(&draw(small, &pictures, "en"));
    assert!(bytes <= 6 * 1024, "a usual form has {bytes} bytes");
}
