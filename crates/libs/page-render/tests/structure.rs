// SPDX-License-Identifier: Apache-2.0
//! What a browser and a screen reader rely on, for each made-up form in each language.
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test stops where it fails"
)]

mod common;

use std::collections::BTreeSet;

use common::{LANGUAGES, MadeUp, draw, forms, language};
use ever_pinler_form_check::{Direction, Kind};
use ever_pinler_page_render::{
    Kept, Look, OtherLanguage, PAGE_TOKEN, Page, Pictures, Says, Shows, TRAP, Thanks,
};
use ever_pinler_templates_api::BrandValues;
use scraper::{ElementRef, Html, Selector};

fn all<'a>(page: &'a Html, selector: &str) -> Vec<ElementRef<'a>> {
    let selector = Selector::parse(selector).expect("a selector");
    page.select(&selector).collect()
}

fn each_page(check: impl Fn(&MadeUp, &str, &Html)) {
    let forms = forms();
    let pictures = forms.pictures();
    for form in &forms.forms {
        for (tag, ..) in LANGUAGES {
            let page = Html::parse_document(&draw(form, &pictures, tag));
            check(form, &format!("{} in {tag}", form.name), &page);
        }
    }
}

#[test]
fn every_place_to_write_in_has_its_label() {
    each_page(|_, name, page| {
        let labels: BTreeSet<&str> = all(page, "label[for]")
            .iter()
            .filter_map(|label| label.attr("for"))
            .collect();
        for input in all(page, "input:not([type=hidden]), select, textarea") {
            let id = input
                .attr("id")
                .unwrap_or_else(|| panic!("{name}: a field without a name"));
            assert!(labels.contains(id), "{name}: {id} has no label");
        }
        for group in all(page, "fieldset") {
            let legends = Selector::parse("legend").expect("a selector");
            assert_eq!(group.select(&legends).count(), 1, "{name}");
        }
    });
}

#[test]
fn a_name_stands_on_a_page_once_and_everything_that_uses_it_finds_it() {
    each_page(|_, name, page| {
        let mut ids = BTreeSet::new();
        for one in all(page, "[id]") {
            let id = one.attr("id").unwrap_or_default();
            assert!(ids.insert(id), "{name}: {id} stands there twice");
        }
        for one in all(page, "[aria-describedby]") {
            let named = one.attr("aria-describedby").unwrap_or_default();
            for id in named.split(' ') {
                assert!(
                    ids.contains(id),
                    "{name}: {id} is read aloud and is not there"
                );
            }
        }
        for one in all(page, "a[href^=\"#\"], label[for]") {
            let id = one
                .attr("for")
                .or_else(|| one.attr("href"))
                .unwrap_or_default();
            assert!(
                ids.contains(id.trim_start_matches('#')),
                "{name}: {id} leads nowhere"
            );
        }
    });
}

#[test]
fn a_page_has_one_title_and_leaves_no_level_out() {
    each_page(|_, name, page| {
        assert_eq!(all(page, "h1").len(), 1, "{name}");
        assert_eq!(all(page, "main").len(), 1, "{name}");
        let mut level = 1;
        let after_the_title = all(page, "h1, h2, h3").into_iter();
        for heading in after_the_title.skip_while(|one| one.value().name() != "h1") {
            let own = heading
                .value()
                .name()
                .trim_start_matches('h')
                .parse()
                .unwrap_or(9);
            assert!(own <= level + 1, "{name}: h{own} after h{level}");
            level = own;
        }
    });
}

#[test]
fn nothing_is_loaded_and_nothing_runs() {
    each_page(|_, name, page| {
        assert_eq!(
            all(page, "script, iframe, object, embed, base, [style]").len(),
            0,
            "{name}"
        );
        assert_eq!(all(page, "link:not([rel=canonical])").len(), 0, "{name}");
        for picture in all(page, "img, source") {
            let address = picture.attr("src").or_else(|| picture.attr("srcset"));
            assert!(address.is_some_and(|one| one.starts_with("/p/")), "{name}");
        }
        for picture in all(page, "img") {
            assert!(
                picture.attr("alt").is_some() && picture.attr("width").is_some(),
                "{name}"
            );
        }
        for one in all(page, "*") {
            let calls = one
                .value()
                .attrs()
                .any(|(attribute, _)| attribute.starts_with("on"));
            assert!(!calls, "{name}: {:?}", one.value());
        }
    });
}

#[test]
fn the_form_works_without_a_script() {
    each_page(|form, name, page| {
        let forms = all(page, "form");
        assert_eq!(forms.len(), 1, "{name}");
        assert_eq!(forms[0].attr("method"), Some("post"));
        assert!(
            forms[0].attr("novalidate").is_some(),
            "the server decides and says why"
        );
        let names: BTreeSet<&str> = all(page, "form [name]")
            .iter()
            .filter_map(|input| input.attr("name"))
            .collect();
        for field in &form.fields {
            // A value that is always the same is known to the server and stands in no page.
            let is_hidden = matches!(field.kind, Kind::Hidden { .. });
            assert!(
                is_hidden || names.contains(field.id.as_str()),
                "{name}: {}",
                field.id
            );
        }
        assert!(names.contains(PAGE_TOKEN) && names.contains(TRAP), "{name}");
        assert!(
            !names.contains("source"),
            "{name}: a fixed value stands in the page"
        );
        assert_eq!(all(page, "form button").len(), 1, "{name}");
        assert_eq!(
            all(page, "[maxlength]").len(),
            0,
            "{name}: a text would be cut in silence"
        );
    });
}

#[test]
fn errors_lead_to_their_fields_and_keep_what_was_typed() {
    let forms = forms();
    let form = forms
        .forms
        .iter()
        .find(|one| one.name == "feedback")
        .expect("the form");
    let page = Html::parse_document(&draw(form, &Pictures::new(), "en"));
    let title: String = all(&page, "title")[0].text().collect();
    assert_eq!(title, "Error: How was it?");
    let lines = all(&page, ".change a");
    let places: Vec<&str> = lines.iter().filter_map(|line| line.attr("href")).collect();
    assert_eq!(
        places,
        ["#f-stars", "#f-again--yes", "#f-email", "#f-rules"]
    );
    let heading: String = all(&page, ".change h2")[0].text().collect();
    assert_eq!(heading, "4 things to change");
    let why: String = all(&page, "#f-why")[0].text().collect();
    assert_eq!(
        why,
        "Because <b>I</b> said \"so\" & more\nand a second line"
    );
    assert_eq!(all(&page, "#f-stars")[0].attr("value"), Some("11"));
    let wrong = all(&page, "[aria-invalid=true]");
    let wrong: Vec<&str> = wrong.iter().filter_map(|one| one.attr("id")).collect();
    let expected = [
        "f-stars",
        "f-again--yes",
        "f-again--no",
        "f-email",
        "f-rules",
    ];
    assert_eq!(wrong, expected);
    let error: String = all(&page, "#e-stars")[0].text().collect();
    assert_eq!(error, "Error: Write 10 or less.");
}

#[test]
fn news_is_never_ticked_unless_somebody_said_so() {
    each_page(|_, name, page| {
        assert_eq!(all(page, "#f-news[checked]").len(), 0, "{name}");
    });
}

/// A page without a form, drawn in this language.
fn page_without_a_form(tag: &str, shows: Shows<'_>) -> Html {
    let (texts, _) = language(tag);
    let page = Page {
        texts,
        title: "Ask us",
        look: &Look::default(),
        brand: &BrandValues::named("Acme".to_owned()),
        pictures: &Pictures::new(),
        languages: &[] as &[OtherLanguage],
        report: Some("/f/ask-0123456789/report"),
        search: None,
        nonce: "bm9uY2U",
        script: Some("/f/form.js"),
        shows,
    };
    let page = Html::parse_document(&page.draw());
    let root = all(&page, "html")[0];
    assert_eq!(root.attr("lang"), Some(tag));
    assert_eq!(root.attr("dir"), Some(texts.direction.as_str()));
    assert_eq!(all(&page, "script[nonce][defer]").len(), 1);
    assert_eq!(
        all(&page, "meta[name=robots]")[0].attr("content"),
        Some("noindex")
    );
    page
}

#[test]
fn the_thanks_page_has_words_of_its_own_or_ours() {
    let kept = [Kept {
        label: "Your name".to_owned(),
        value: "Ada\nLovelace".to_owned(),
    }];
    let own = Thanks {
        heading: Some("Got it"),
        text: Some("We call you today."),
        news: true,
        go_on: Some(("To our site", "https://acme.example/")),
        kept: &kept,
    };
    let page = page_without_a_form("en", Shows::Thanks(own));
    let words: String = all(&page, "main")[0].text().collect();
    let expected = "Got itWe call you today.Thanks! Check your inbox to confirm your subscription.To our siteWhat you \
                    sentYour nameAda\nLovelace";
    assert_eq!(words, expected);

    let away = Thanks {
        go_on: Some(("Click", "javascript:alert(1)")),
        ..Thanks::default()
    };
    let page = page_without_a_form("de", Shows::Thanks(away));
    let words: String = all(&page, "main")[0].text().collect();
    let (texts, _) = language("de");
    assert_eq!(
        words,
        format!("{}{}", texts.thanks.heading, texts.thanks.text)
    );
}

#[test]
fn a_page_without_a_form_says_one_sentence() {
    let (texts, _) = language("ar");
    assert_eq!(texts.direction, Direction::Rtl);
    let says = Says {
        heading: &texts.states.closed,
        text: Some("نعود في الربيع."),
        kept: &[],
    };
    let page = page_without_a_form("ar", Shows::Says(says));
    let heading: String = all(&page, "h1")[0].text().collect();
    assert_eq!(heading, texts.states.closed);
    assert_eq!(all(&page, "form, dl").len(), 0);
}
