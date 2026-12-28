// SPDX-License-Identifier: Apache-2.0
//! The data files of the module `forms`: sentences and countries in ten languages, spam phrases and robots.

#![allow(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::BTreeSet;

use ever_pinler_form_check::{
    CountryNames, Direction, Fault, PageTexts, Robots, SpamReason, SpamWords,
};
use time::macros::date;

macro_rules! in_ten_languages {
    ($name:literal) => {{
        macro_rules! one_file {
            ($language:literal) => {
                (
                    $language,
                    include_str!(concat!(
                        "../../../modules/forms/data/",
                        $name,
                        ".",
                        $language,
                        ".yaml"
                    )),
                )
            };
        }
        [
            one_file!("en"),
            one_file!("de"),
            one_file!("fr"),
            one_file!("es"),
            one_file!("it"),
            one_file!("nl"),
            one_file!("pt"),
            one_file!("pl"),
            one_file!("ar"),
            one_file!("he"),
        ]
    }};
}

fn texts(language: &str) -> PageTexts {
    let files = in_ten_languages!("page-texts");
    let (_, file) = files
        .iter()
        .find(|(name, _)| *name == language)
        .expect("a file");
    PageTexts::read(file).expect("sentences")
}

#[test]
fn every_language_has_every_sentence() {
    for (language, file) in in_ten_languages!("page-texts") {
        let texts = PageTexts::read(file).unwrap_or_else(|why| panic!("{language}: {why}"));
        assert_eq!(texts.language.as_str(), language);
        let runs_right = matches!(language, "ar" | "he");
        assert_eq!(texts.direction == Direction::Rtl, runs_right, "{language}");
    }
}

#[test]
fn no_sentence_is_left_in_english() {
    fn sentences(file: &str) -> BTreeSet<String> {
        let sentence = |line: &str| {
            let (_, text) = line.split_once(": \"")?;
            let is_sentence = text.chars().filter(|sign| sign.is_alphabetic()).count() > 8;
            is_sentence.then(|| text.to_owned())
        };
        file.lines().filter_map(sentence).collect()
    }
    let files = in_ten_languages!("page-texts");
    let english = sentences(files[0].1);
    for (language, file) in &files[1..] {
        let same: Vec<_> = sentences(file).intersection(&english).cloned().collect();
        // The day, the time and the title stand as words in braces.
        let same: Vec<_> = same.iter().filter(|text| !text.contains('{')).collect();
        assert_eq!(same, Vec::<&String>::new(), "{language}");
    }
}

#[test]
fn a_file_with_a_mistake_is_not_taken() {
    let file = in_ten_languages!("page-texts")[0].1;
    let without = |from: &str, to: &str| {
        assert!(file.contains(from), "{from}");
        PageTexts::read(&file.replacen(from, to, 1))
            .expect_err(from)
            .to_string()
    };
    assert!(without("opens on {time}", "opens soon").contains("states.planned"));
    assert!(without("{company} gets", "{firm} gets").contains("form.who_gets_it"));
    assert!(without("Fill this in.", "").contains("errors.needed"));
    assert!(without("    one: \"Choose one.\"\n", "").contains("fields.at_most"));
    assert!(without("  - \"January\"\n", "").contains("12 months"));
    without("  needed:", "  needed_too:");
}

#[test]
fn a_number_takes_the_form_of_its_language() {
    let to_change = |language: &str, count: usize| {
        let texts = texts(language);
        texts.count(&texts.form.to_change, count)
    };
    assert_eq!(to_change("en", 1), "1 thing to change");
    assert_eq!(to_change("en", 2), "2 things to change");
    assert_eq!(to_change("fr", 1), "1 réponse à modifier");
    assert_eq!(to_change("pl", 3), "3 odpowiedzi do zmiany");
    assert_eq!(to_change("ar", 2), "إجابتان تحتاجان إلى تعديل");
    assert_eq!(to_change("ar", 3), "3 إجابات تحتاج إلى تعديل");
    assert_eq!(to_change("ar", 11), "11 إجابة تحتاج إلى تعديل");
    assert_eq!(to_change("he", 2), "שתי תשובות לתיקון");
    let minutes = |count: usize| {
        let texts = texts("pl");
        texts.count(&texts.form.try_again_in, count)
    };
    assert!(minutes(3).contains("3 minuty"));
    assert!(minutes(13).contains("13 minut."));
    assert!(minutes(22).contains("22 minuty"));
    assert!(minutes(5).contains("5 minut."));
}

#[test]
fn days_and_numbers_are_written_as_the_language_does() {
    let day = date!(2027 - 03 - 04);
    assert_eq!(texts("en").day(day), "4 March 2027");
    assert_eq!(texts("de").day(day), "4. März 2027");
    assert_eq!(texts("es").day(day), "4 de marzo de 2027");
    assert_eq!(texts("pl").day(day), "4 marca 2027");
    assert_eq!(texts("he").day(day), "4 במרץ 2027");
    assert_eq!(
        texts("en").day_and_time(day, "09:00"),
        "4 March 2027, 09:00"
    );
    let long = Fault::TooLong {
        most: 5_000,
        now: 12_345,
    };
    assert_eq!(
        texts("en").say(&long),
        "Shorten this to 5000 characters. It has 12,345."
    );
    assert_eq!(
        texts("de").say(&long),
        "Kürzen Sie das auf 5000 Zeichen. Jetzt sind es 12.345."
    );
}

#[test]
fn every_language_names_every_country() {
    for (language, file) in in_ten_languages!("countries") {
        let names = CountryNames::read(file).unwrap_or_else(|why| panic!("{language}: {why}"));
        assert_eq!(names.language.as_str(), language);
        assert!(names.name("DE").is_some() && names.name("XX").is_none());
    }
    let file = in_ten_languages!("countries")[0].1;
    let missing = file.replacen("  - { code: \"DE\", name: \"Germany\" }\n", "", 1);
    let refused = CountryNames::read(&missing).expect_err("a country is missing");
    assert!(refused.to_string().contains("DE"), "{refused}");
}

#[test]
fn an_offer_nobody_asked_for_is_found() {
    let file = include_str!("../../../modules/forms/data/spam-words.yaml");
    let words = SpamWords::read(file).expect("phrases");
    let form = "Tell us about your business loan without fees";
    let rows = [
        (
            "We offer guest post on your site with DoFollow links",
            Some(SpamReason::LinksForSale),
        ),
        ("Make m0ney online today", Some(SpamReason::EasyMoney)),
        ("Bestes Online-Casino", Some(SpamReason::Betting)),
        ("I need a business loan without delay", None),
        (
            "How do I get to the first page of the search results?",
            None,
        ),
        ("Could you show me how invoices work?", None),
        ("Können Sie mir zeigen, wie Rechnungen funktionieren?", None),
        ("", None),
    ];
    for (text, reason) in rows {
        assert_eq!(words.first_in(text, form), reason, "{text}");
    }
    let asked = words.first_in("I need a business loan without delay", "Contact");
    assert_eq!(asked, Some(SpamReason::EasyMoney));
}

#[test]
fn a_program_that_opens_pages_by_itself_is_known() {
    let file = include_str!("../../../modules/forms/data/robots.yaml");
    let robots = Robots::read(file).expect("robots");
    let programs = [
        "",
        "Mozilla/5.0 (compatible; ExampleBot/2.1; +https://example.com/bot.html)",
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/140.0.0.0 Safari/537.36",
        "curl/8.9.1",
        "python-requests/2.32",
        "ExampleLinkPreview/1.0",
    ];
    for name in programs {
        assert!(robots.has(name), "{name}");
    }
    let browsers = [
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1",
        "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0",
        "Mozilla/5.0 (Linux; Android 13; CUBOT NOTE 50) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36",
    ];
    for name in browsers {
        assert!(!robots.has(name), "{name}");
    }
}
