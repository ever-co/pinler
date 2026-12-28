// SPDX-License-Identifier: Apache-2.0

use ever_pinler_templates_api::TemplateText;
use serde_json::{Value, json};

use super::rules::{About, Checked, check};
use super::*;
use crate::tables::kinds::{StoredKind, StoredPurpose};

const PAGE: &str = "https://slotwise.test/new";
const NOTHING: [(String, String, String); 0] = [];

fn line(text: &str) -> Value {
    json!([{ "words": { "text": text } }])
}

fn paragraph(text: &str) -> Value {
    json!({ "content": { "text": { "line": line(text) } } })
}

fn button(label: &str, address: &str) -> Value {
    let to = json!({ "address": { "address": address } });
    json!({ "content": { "button": { "line": line(label), "to": to } } })
}

fn picture(words: &str, address: Option<&str>) -> Value {
    let mut picture = json!({ "picture": uuid::Uuid::nil(), "words": words });
    if let Some(address) = address {
        picture["to"] = json!({ "address": { "address": address } });
    }
    json!({ "content": { "picture": picture } })
}

/// A text no rule says anything about.
struct Text {
    kind: StoredKind,
    purpose: StoredPurpose,
    language: &'static str,
    subject: Value,
    preview: Value,
    blocks: Vec<Value>,
}

fn good() -> Text {
    Text {
        kind: StoredKind::EMail,
        purpose: StoredPurpose::Marketing,
        language: "en",
        subject: line("Your calendar fills itself now"),
        preview: line("Guests book the hours you leave open"),
        blocks: vec![
            paragraph("Hello, your guests can now book you at any hour. You keep the last word."),
            button("See how it works", PAGE),
        ],
    }
}

fn letter() -> Text {
    Text {
        kind: StoredKind::Letter,
        purpose: StoredPurpose::Outreach,
        ..good()
    }
}

fn german() -> Text {
    Text {
        language: "de-AT",
        subject: line("Ihr Kalender füllt sich selbst"),
        preview: line("Gäste buchen Ihre freien Stunden"),
        blocks: vec![
            paragraph("Guten Tag, Ihre Gäste buchen Sie jetzt rund um die Uhr."),
            button("So geht es", PAGE),
        ],
        ..good()
    }
}

impl Text {
    fn with(mut self, block: Value) -> Self {
        self.blocks.push(block);
        self
    }

    /// In the place of the first paragraph.
    fn saying(mut self, block: Value) -> Self {
        self.blocks[0] = block;
        self
    }

    fn checked(&self, book: &Book) -> Checked {
        let body = json!({ "v": "1", "blocks": self.blocks });
        let text = json!({ "subject": self.subject, "preview": self.preview, "body": body });
        let text: TemplateText = serde_json::from_value(text).expect("a text");
        let about = About {
            kind: self.kind,
            purpose: self.purpose,
            language: self.language,
        };
        check(book, &text, &about)
    }

    /// Every finding: its rule, its place and its sentence.
    fn found(&self) -> Vec<(String, String, String)> {
        let checked = self.checked(Book::built_in().expect("the book"));
        let findings = checked.findings.into_iter();
        findings
            .map(|one| (one.rule, one.place.unwrap_or_default(), one.says))
            .collect()
    }
}

#[track_caller]
fn finds(text: &Text, rule: &str, place: &str, says: &str) {
    let one = (rule.to_owned(), place.to_owned(), says.to_owned());
    assert_eq!(text.found(), [one]);
}

#[test]
fn a_good_text_has_no_finding() {
    for text in [good(), letter(), german()] {
        assert_eq!(text.found(), NOTHING, "{}", text.language);
    }
}

#[test]
fn an_empty_text_says_what_is_missing() {
    let empty = Text {
        subject: json!([]),
        preview: json!([]),
        blocks: vec![paragraph("  ")],
        ..good()
    };
    let rules: Vec<String> = empty.found().into_iter().map(|one| one.0).collect();
    assert_eq!(
        rules,
        ["no-subject", "no-text", "no-preview", "nothing-to-do"]
    );
    let only_a_picture = Text {
        blocks: vec![picture("Our new calendar", Some(PAGE))],
        ..good()
    };
    let says = "There is no button and no question. Say what the reader can do next.";
    finds(&only_a_picture, "nothing-to-do", "", says);
}

#[test]
fn a_field_has_to_exist_and_to_have_a_way_out() {
    let field = |name: &str| json!({ "field": { "field": name } });
    let says = |field: Value| json!({ "content": { "text": { "line": [field] } } });
    let with = |field: Value| good().with(says(field));
    let nearly = with(field("contact.frist_name"));
    let sentence = "There is no field contact.frist_name. Did you mean contact.first_name?";
    finds(&nearly, "unknown-field", "blocks.3", sentence);
    let strange = with(field("invoice.number"));
    finds(
        &strange,
        "unknown-field",
        "blocks.3",
        "There is no field invoice.number.",
    );

    let bare = with(field("contact.first_name"));
    let sentence =
        "contact.first_name can be empty. Say what stands there then, or leave those people out.";
    finds(&bare, "field-can-be-empty", "blocks.3", sentence);
    let name = "contact.first_name";
    let otherwise = json!({ "field": { "field": name, "when_empty": { "say": "there" } } });
    let left_out = json!({ "field": { "field": name, "when_empty": "leave-out" } });
    let only_then = json!({ "when": {
        "condition": { "known": name },
        "then": [field(name)],
        "otherwise": line("there"),
    } });
    for safe in [otherwise, left_out, only_then] {
        assert_eq!(with(safe).found(), NOTHING);
    }
    let wrong_side = json!({ "when": {
        "condition": { "not-known": name },
        "then": [field(name)],
        "otherwise": line("there"),
    } });
    finds(
        &with(wrong_side),
        "field-can-be-empty",
        "blocks.3",
        sentence,
    );
    let mut block = says(field(name));
    block["when"] = json!({ "known": name });
    assert_eq!(
        good().with(block).found(),
        NOTHING,
        "the block shows only then"
    );
}

#[test]
fn what_somebody_forgot_to_fill_in_holds_the_text() {
    for (text, found) in [
        ("Dear [Name], how are you?", "[Name]"),
        ("Dear <First name>, how are you?", "<First name>"),
        ("Dear {{name}}, how are you?", "{name}"),
        ("Lorem ipsum dolor sit amet. Do you agree?", "lorem ipsum"),
        ("Will you write to hello@example.com?", "example.com"),
        ("Do you know John Doe?", "john doe"),
    ] {
        let sentence = format!("This looks left over: {found}");
        finds(
            &good().with(paragraph(text)),
            "left-over",
            "blocks.3",
            &sentence,
        );
    }
    let address = good().with(button("Book", "https://example.com/book"));
    let rules: Vec<String> = address.found().into_iter().map(|one| one.0).collect();
    assert_eq!(rules, ["left-over", "many-buttons"]);
    for usual in [
        "We help your company grow, and you choose how fast.",
        "All you have to do is pick an hour. You see [1] below.",
        "Your todo list and your placeholder texts are in one place.",
        "You find the link here: <3",
    ] {
        assert_eq!(good().with(paragraph(usual)).found(), NOTHING, "{usual}");
    }
    let spanish = Text {
        language: "es",
        ..good().with(paragraph("Todo listo para usted, John Doe."))
    };
    assert_eq!(spanish.found(), NOTHING, "todo is a usual word there");
}

#[test]
fn a_button_and_a_link_open_something() {
    let nowhere = Text {
        blocks: vec![good().blocks[0].clone(), button("Book", "")],
        ..good()
    };
    finds(
        &nowhere,
        "leads-nowhere",
        "blocks.2",
        "The button \"Book\" leads nowhere.",
    );
    let link = |address: &str| {
        let link = json!({ "address": { "address": address } });
        let pieces = json!([
            { "words": { "text": "our ", "link": link } },
            { "words": { "text": "prices", "bold": true, "link": link } },
        ]);
        good().with(json!({ "content": { "text": { "line": pieces } } }))
    };
    let sentence = "The link \"our prices\" leads nowhere.";
    finds(
        &link("http://slotwise.test"),
        "leads-nowhere",
        "blocks.3",
        sentence,
    );
    finds(&link("https://"), "leads-nowhere", "blocks.3", sentence);
    finds(&link("mailto:"), "leads-nowhere", "blocks.3", sentence);
    for fine in [PAGE, "mailto:team@slotwise.test"] {
        assert_eq!(link(fine).found(), NOTHING);
    }
}

#[test]
fn a_picture_that_opens_a_page_says_what_it_shows() {
    let silent = good().with(picture("", Some(PAGE)));
    let sentence = "Say what this picture shows, or mark it as decoration.";
    finds(&silent, "picture-without-words", "blocks.3", sentence);
    for fine in [picture("", None), picture("The new calendar", Some(PAGE))] {
        assert_eq!(good().with(fine).found(), NOTHING);
    }
}

#[test]
fn a_subject_fits_on_a_phone_and_the_preview_adds_to_it() {
    let with = |subject: &str| Text {
        subject: line(subject),
        ..good()
    };
    let long = "a".repeat(61);
    let sentence = "The subject has 61 characters. Phones cut it at about 60.";
    finds(&with(&long), "subject-too-long", "subject", sentence);
    let sentence = "The subject has 19 characters. There is room to say what the mail is about.";
    finds(&with(&long[..19]), "subject-too-short", "subject", sentence);
    for fine in [&long[..60], &long[..20]] {
        assert_eq!(with(fine).found(), NOTHING);
    }
    let with = |preview: Value| Text { preview, ..good() };
    let sentence = "Without a preview text, mail programs show the first words of the mail.";
    finds(&with(json!([])), "no-preview", "preview", sentence);
    let same = with(line("your calendar fills itself now."));
    let sentence =
        "The preview text says the same as the subject. Readers see both beside each other.";
    finds(&same, "preview-like-subject", "preview", sentence);
}

#[test]
fn a_text_does_not_shout() {
    let with = |text: &str| good().with(paragraph(text));
    let sentence = "2 words are in capitals.";
    finds(&with("You get EVERYTHING TODAY."), "capitals", "", sentence);
    finds(
        &with("You win! You win!"),
        "exclamation-marks",
        "",
        "2 exclamation marks. One is enough.",
    );
    let sentence = "Spam filters may look for these words: act now, money back guarantee";
    finds(
        &with("Act now, you have a money-back guarantee."),
        "spam-words",
        "",
        sentence,
    );
    assert_eq!(
        with("You can pay in USD in the USA, ENTIRELY as you like!").found(),
        NOTHING
    );
    let shouts = Text {
        blocks: vec![paragraph("KOSTENLOS und SOFORT für Sie?")],
        ..german()
    };
    finds(&shouts, "capitals", "", "2 words are in capitals.");
}

#[test]
fn a_text_asks_for_one_thing_and_talks_to_the_reader() {
    let silent = Text {
        blocks: vec![paragraph("Your guests can now book you.")],
        ..good()
    };
    let sentence = "There is no button and no question. Say what the reader can do next.";
    finds(&silent, "nothing-to-do", "", sentence);
    let asks = Text {
        blocks: vec![paragraph("Does Tuesday suit you?")],
        ..good()
    };
    assert_eq!(asks.found(), NOTHING);
    let two = good().with(button("Book", PAGE));
    let sentence = "2 buttons ask for 2 things. Keep the one that matters.";
    finds(&two, "many-buttons", "", sentence);

    let we = good().saying(paragraph(
        "We built our tool for us and our friends in the US. We like it.",
    ));
    finds(&we, "more-we-than-you", "", "5 times we, 2 times you.");
    let wir = german().saying(paragraph(
        "Wir bauen, was uns gefällt, und unsere Kunden mögen uns.",
    ));
    let found = wir.found();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "more-we-than-you");
}

#[test]
fn long_sentences_are_counted_and_short_forms_end_none() {
    let words = |count: usize| "you ".repeat(count).trim_end().to_owned();
    let with = |text: String| Text {
        // Whether it is easy to read is asked elsewhere.
        language: "de",
        ..german().with(paragraph(&text))
    };
    let one = with(format!("{}. {}.", words(26), words(25)));
    finds(
        &one,
        "long-sentences",
        "",
        "One sentence has more than 25 words.",
    );
    let two = with(format!("{}! {}", words(26), words(26)));
    finds(
        &two,
        "long-sentences",
        "",
        "2 sentences have more than 25 words.",
    );
    let short_form = with(format!(
        "{} z. B. {} usw. {}.",
        words(10),
        words(10),
        words(10)
    ));
    finds(
        &short_form,
        "long-sentences",
        "",
        "One sentence has more than 25 words.",
    );
}

#[test]
fn reading_ease_is_measured_where_it_can_be() {
    let hard = "Notwithstanding considerable organisational complexity, comprehensive administrative \
        reorganisation necessitates extraordinarily sophisticated interdepartmental communication \
        capabilities. Your organisational representatives systematically investigate alternative \
        implementation possibilities. Unquestionably, technological modernisation revolutionises \
        individual responsibilities.";
    let found = good().with(paragraph(hard)).found();
    let [(rule, _, says)] = &found[..] else {
        unreachable!("one finding: {found:?}");
    };
    assert_eq!(rule, "hard-to-read");
    let end = "of 100, which is hard work for many readers. Shorter words and sentences help.";
    assert!(
        says.starts_with("The reading ease is ") && says.ends_with(end),
        "{says}"
    );

    let book = Book::built_in().expect("the book");
    let not_measured = german().checked(book).not_measured;
    assert_eq!(
        not_measured,
        ["Reading ease is not measured in this language."]
    );
    assert_eq!(good().checked(book).not_measured, Vec::<String>::new());
}

#[test]
fn only_a_letter_can_be_too_long() {
    let long = paragraph(&"You see it. ".repeat(67));
    let text = letter().saying(long.clone());
    let sentence = "This letter has 205 words, more than 200.";
    finds(&text, "letter-too-long", "", sentence);
    assert_eq!(good().saying(long).found(), NOTHING);
}

/// Whoever runs Pinler changes a file and not the program.
#[test]
fn a_rule_that_is_changed_in_the_file_changes_the_answer() {
    let rules = include_str!("../../data/checks.yaml");
    let words = include_str!("../../data/words.en.yaml");
    let changed = rules.replace("    most: 60\n", "    most: 25\n");
    let changed = changed.replace("Phones cut it at about", "Our own limit is");
    let book = Book::read(&changed, &[words]).expect("a book");
    let checked = good().checked(&book);
    let [finding] = &checked.findings[..] else {
        unreachable!("one finding: {checked:?}");
    };
    assert_eq!(
        finding.says,
        "The subject has 30 characters. Our own limit is 25."
    );
    assert!(!checked.holds());
    let held = changed.replace(
        "subject-too-long:\n    holds: false",
        "subject-too-long:\n    holds: true",
    );
    let book = Book::read(&held, &[words]).expect("a book");
    assert!(good().checked(&book).holds());
    let broken = rules.replace("holds: true", "hold: true");
    assert!(Book::read(&broken, &[words]).is_err());
}

/// What stands in no text of these tests is asked by somebody else, and this list says by whom.
#[test]
fn every_rule_of_the_book_is_asked() {
    let source = include_str!("rules.rs");
    let elsewhere = [
        "no-postal-address", // the brand kit
        "no-way-out",        // the finished mail
        "no-origin",         // the finished mail
        "forbidden-word",    // the voice
        "unknown-figure",    // the voice
        "link-is-gone",      // trying the links
        "link-not-reached",  // trying the links
        "too-large",         // the finished mail
        "hard-to-see",       // the brand kit
    ];
    let book = Book::built_in().expect("the book");
    for rule in book.names() {
        let is_asked = source.contains(&format!("\"{rule}\""));
        assert_eq!(is_asked, !elsewhere.contains(&rule), "{rule}");
    }
}

/// No text makes the rules slow or stops them. This one is as large as a request may be, with nothing but small words.
#[test]
fn the_largest_text_is_read_in_a_moment() {
    let blocks: Vec<Value> = (0..100)
        .map(|_| paragraph(&"[<{ you we ! WIR a.b.c ".repeat(800)))
        .collect();
    let large = Text { blocks, ..good() };
    let began = std::time::Instant::now();
    assert_ne!(large.found(), NOTHING);
    // It takes seconds. A walk through the text for every word would take many minutes, also on a fast machine.
    assert!(began.elapsed().as_secs() < 90, "{:?}", began.elapsed());
}
