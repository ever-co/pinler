// SPDX-License-Identifier: Apache-2.0
//! What the old tests of the readability tool asked for, one test for each of them.

use std::time::{Duration, Instant};

use ever_pinler_readability::{Band, analyze, count_syllables};

mod made;

/// The old tests stopped the clock here. Code built without optimisation gets ten times as long, which a step that reads
/// the rest of the text again and again would still not keep.
const SOON: Duration = Duration::from_millis(if cfg!(debug_assertions) { 15_000 } else { 1500 });

/// Counted by hand with dictionary syllables: 47 words, 4 sentences, 68 syllables, grade 6.06, ease 72.51.
const LIBRARY_PASSAGE: &str = "The library opens at nine in the morning. Visitors can borrow books, read newspapers, and use the computers for free. On weekends, the children's room hosts a story club that families enjoy. Please return each book before the due date so that other readers can find it.";

#[test]
fn a_grade_and_an_ease_counted_by_hand() {
    let report = analyze(LIBRARY_PASSAGE);
    assert_eq!(report.words, 47);
    assert_eq!(report.sentences, 4);
    assert_eq!(report.syllables, 68);
    assert!((report.flesch_kincaid_grade - 6.06).abs() <= 0.5);
    assert!((report.flesch_reading_ease - 72.51).abs() <= 0.5);
    assert!((report.average_syllables_per_word - 1.45).abs() < f64::EPSILON);
    assert_eq!(report.band, Some(Band::FairlyEasy));
    assert_eq!(report.tips, Vec::<String>::new());
}

#[test]
fn english_syllables_with_the_usual_exceptions() {
    let words = [
        ("the", 1),
        ("table", 2),
        ("settled", 2),
        ("makes", 1),
        ("places", 2),
        ("wanted", 2),
        ("jumped", 1),
        ("being", 2),
        ("radio", 3),
        ("usually", 4),
    ];
    for (word, syllables) in words {
        assert_eq!(count_syllables(word), syllables, "{word}");
    }
}

#[test]
fn a_text_of_markup_only_has_zeros_and_no_tips() {
    let report = analyze("  \n\n<p></p> https://example.com/page ---");
    assert_eq!(report, analyze(""));
    assert_eq!(report.words, 0);
    assert_eq!(report.band, None);
    assert_eq!(report.tips, Vec::<String>::new());
}

#[test]
fn abbreviations_decimals_and_markup_do_not_end_a_sentence() {
    let text = "Dr. Smith met Mr. Jones at 5 p.m. on Main St. near the U.S. border. They talked, e.g. about rates of 3.5 percent, with J. K. Lee. Then they left.";
    assert_eq!(analyze(text).sentences, 3);
    let list = analyze("We sell apples, pears, etc. Prices vary.");
    assert_eq!(list.sentences, 2);
    let markup = analyze(
        "# Big heading\n\n- first item\n- second item\n\nSee [the docs](https://example.com/docs) now.\n\n<p>Last <em>one</em>.</p>",
    );
    assert_eq!(markup.paragraphs, 4);
    assert_eq!(markup.sentences, 5);
}

#[test]
fn scripts_styles_comments_links_and_mail_addresses_are_dropped() {
    let text = [
        "<style>p { color: red; }</style><SCRIPT type=\"x\">var a = \"Hidden words here.\";</script >Kept one.",
        "<!-- hidden note. -->Kept two.",
        "See [the Garden (2020) page](https://example.com/wiki/Garden_(2020)) today.",
        "Write to @team@example.com or sales@example.com soon.",
    ];
    let report = analyze(&text.join("\n\n"));
    assert_eq!(report.words, 14);
    assert_eq!(report.sentences, 4);
    assert_eq!(analyze("<script>one two. <script>three four.").words, 4);
}

#[test]
fn any_text_of_100_000_characters_takes_linear_time() {
    for text in made::slow_texts() {
        let started = Instant::now();
        let _ = analyze(&text);
        let taken = started.elapsed();
        let start: String = text.chars().take(8).collect();
        assert!(taken < SOON, "{start:?} took {taken:?}");
    }
}

#[test]
fn tips_name_the_numbers() {
    let long = analyze(&made::sentences(12, 26));
    assert_eq!(long.long_sentences.len(), 10);
    assert_eq!(long.long_sentence_count, 12);
    let split = "12 sentences have more than 25 words. Split them.";
    assert!(long.tips.iter().any(|tip| tip == split));
    let hard = analyze(
        "Comprehensive organizational transformation necessitates considerable institutional commitment.",
    );
    let grade = format!(
        "Grade {} is college level. Aim for grade 8 for a general audience.",
        hard.flesch_kincaid_grade
    );
    assert!(hard.tips.contains(&grade), "{:?}", hard.tips);
    let passive = analyze(
        "The work was finished early. The data were collected last year. The car is red. It is indeed true.",
    );
    assert_eq!(passive.passive_hints, 2);
    assert_eq!(analyze(&made::sentences(1, 239)).reading_minutes, 2);
}
