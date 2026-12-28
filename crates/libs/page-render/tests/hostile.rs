// SPDX-License-Identifier: Apache-2.0
//! Two hundred texts that try to become markup, in every place where somebody can write.
#![allow(clippy::expect_used, reason = "a test stops where it fails")]

mod common;

use common::{draw, forms};
use ever_pinler_core::language::Language;
use ever_pinler_form_check::{Field, FieldId, InLanguages, Kind, Sent};
use ever_pinler_page_render::{Look, Page, Part, Pictures, Says, Shows, unfit};
use ever_pinler_templates_api::{BrandValues, FooterLink};
use scraper::Html;
use serde_json::{Value as Json, json};

/// What people write who want a page to run something. Each stands alone and behind the ends of what could be open.
const ATTEMPTS: [&str; 40] = [
    "<script>alert(1)</script>",
    "<ScRiPt src=//evil.example/x.js></sCrIpT>",
    "<img src=x onerror=alert(1)>",
    "<svg/onload=alert(1)>",
    "<svg><script>alert&#40;1&#41;</script></svg>",
    "<iframe srcdoc='<script>alert(1)</script>'></iframe>",
    "<a href=\"javascript:alert(1)\">x</a>",
    "javascript:alert(1)",
    "data:text/html;base64,PHNjcmlwdD4=",
    "<style>*{display:none}</style>",
    "<link rel=stylesheet href=//evil.example/x.css>",
    "<base href=//evil.example/>",
    "<meta http-equiv=refresh content='0;url=//evil.example'>",
    "<form action=//evil.example><input name=password>",
    "<input autofocus onfocus=alert(1)>",
    "<button formaction=//evil.example>Send</button>",
    "<!-- a comment that never ends",
    "--><b>",
    "<![CDATA[<b>]]>",
    "<?xml version='1.0'?>",
    "\" onclick=\"alert(1)",
    "' onclick='alert(1)",
    "\" autofocus onfocus=alert(1) x=\"",
    "`onmouseover=alert(1)`",
    "x\u{0}<b>y",
    "\u{3c}\u{200b}script>",
    "\u{ff1c}script\u{ff1e}",
    "&lt;script&gt;alert(1)&lt;/script&gt;",
    "&#60;script&#62;",
    "&amp;lt;b&amp;gt;",
    "}body{display:none}",
    "expression(alert(1))",
    "url(//evil.example)",
    "{{ contact.first_name }}{% if 1 %}",
    "${alert(1)}",
    "\u{202e}gnihsihp\u{202c}",
    "\r\nSet-Cookie: a=b\r\n",
    "\u{FFFE}\u{FDD0}\u{7}<b>",
    "<b",
    "&",
];
const ENDS: [&str; 5] = [
    "",
    "\">",
    "'>",
    "</title></style></textarea></select></option>",
    "--></script></p></div></form>",
];

/// The tags of a page with the names of their attributes, in order.
fn skeleton(page: &str) -> Vec<String> {
    let page = Html::parse_document(page);
    let mut tags = Vec::new();
    for node in page.tree.nodes() {
        if let Some(element) = node.value().as_element() {
            let mut names: Vec<&str> = element.attrs().map(|(name, _)| name).collect();
            names.sort_unstable();
            tags.push(format!("{} {}", element.name(), names.join(" ")));
        }
        if node.value().is_comment() {
            tags.push("a comment".to_owned());
        }
    }
    tags
}

/// The text as a browser holds it after it was read.
fn as_read(text: &str) -> String {
    let is_kept = |sign: &char| {
        let is_free = matches!(u32::from(*sign), 0xFDD0..=0xFDEF | 0xFFFE | 0xFFFF);
        matches!(sign, '\n' | '\r' | '\t') || !(sign.is_control() || is_free)
    };
    text.chars().filter(is_kept).collect()
}

fn everywhere(text: &str) -> InLanguages {
    let english = Language::parse("en").expect("a language");
    InLanguages::from([(english, text.to_owned())])
}

/// Each written text of a document is this one now. Names, kinds and addresses stay as they are.
fn say(document: &mut Json, text: &str) {
    match document {
        Json::Object(members) => {
            for (name, member) in members {
                if matches!(name.as_str(), "text" | "words") && member.is_string() {
                    *member = Json::from(text);
                } else {
                    say(member, text);
                }
            }
        }
        Json::Array(list) => list.iter_mut().for_each(|one| say(one, text)),
        _ => {}
    }
}

fn hostile(field: &Field, text: &str) -> Field {
    let mut field = field.clone();
    if !field.label.is_empty() {
        field.label = everywhere(text);
    }
    if !field.help.is_empty() {
        field.help = everywhere(text);
    }
    if let Kind::ChooseOne { choices } | Kind::ChooseSeveral { choices, .. } = &mut field.kind {
        for choice in choices {
            choice.label = everywhere(text);
        }
    }
    if let Kind::News { texts, .. } = &mut field.kind {
        for one in texts.values_mut() {
            one.text = String::from(text);
        }
    }
    field
}

#[test]
fn two_hundred_hostile_texts_stay_texts() {
    let made_up = forms();
    let pictures = made_up.pictures();
    let mut tried = 0;
    for form in &made_up.forms {
        let write = |text: &str| {
            let mut form = form.clone();
            form.title = everywhere(text);
            form.fields = form
                .fields
                .iter()
                .map(|field| hostile(field, text))
                .collect();
            let mut parts = serde_json::to_value(&form.parts).expect("JSON");
            say(&mut parts, text);
            form.parts = serde_json::from_value::<Vec<Part>>(parts).expect("parts");
            for part in &mut form.parts {
                if let Part::Questions(questions) = part {
                    for one in questions {
                        one.question = everywhere(text);
                    }
                }
            }
            if !form.button.is_empty() {
                form.button = everywhere(text);
            }
            if !form.search.is_empty() {
                form.search = everywhere(text);
            }
            let brand = &mut form.brand;
            brand.name = String::from(text);
            for line in [
                &mut brand.legal_name,
                &mut brand.postal_address,
                &mut brand.legal_line,
                &mut brand.footer_line,
                &mut brand.face,
            ] {
                *line = line.is_some().then(|| text.to_owned());
            }
            for link in &mut brand.footer_links {
                link.word = String::from(text);
            }
            if let Some(sent) = &mut form.sent {
                for (_, value) in sent {
                    *value = String::from(text);
                }
            }
            draw(&form, &pictures, "en")
        };
        let expected = skeleton(&write("Harmless words"));
        for end in ENDS {
            for attempt in ATTEMPTS {
                let text = format!("{end}{attempt}");
                let page = write(&text);
                assert_eq!(skeleton(&page), expected, "{}: {text}", form.name);
                tried += 1;
            }
        }
    }
    assert_eq!(tried, 200 * made_up.forms.len());
}

#[test]
fn a_hostile_text_is_read_as_it_was_written() {
    let (texts, _) = common::language("en");
    let brand = BrandValues::named("Acme".to_owned());
    for end in ENDS {
        for attempt in ATTEMPTS {
            let text = format!("{end}{attempt}");
            let says = Says {
                heading: &text,
                text: None,
                kept: &[],
            };
            let page = Page {
                texts,
                title: &text,
                look: &Look::default(),
                brand: &brand,
                pictures: &Pictures::new(),
                languages: &[],
                report: None,
                search: None,
                nonce: "bm9uY2U",
                script: None,
                shows: Shows::Says(says),
            };
            let page = Html::parse_document(&page.draw());
            let heading = scraper::Selector::parse("h1").expect("a selector");
            let read: String = page.select(&heading).flat_map(|one| one.text()).collect();
            assert_eq!(read, as_read(&text));
        }
    }
}

#[test]
fn an_address_that_runs_something_is_no_link() {
    let made_up = forms();
    let mut form = made_up.forms[0].clone();
    let link = |address: &str| json!({ "address": { "address": address } });
    for address in [
        "javascript:alert(1)",
        "data:text/html,x",
        "http://acme.example",
        "\" onclick=\"x",
    ] {
        let blocks = json!({ "v": "1", "blocks": [
            { "content": { "button": { "line": [{ "words": { "text": "Go" } }], "to": link(address) } } },
            { "content": { "text": { "line": [{ "words": { "text": "there", "link": link(address) } }] } } },
        ] });
        let text = serde_json::from_value(blocks).expect("blocks");
        assert_eq!(unfit(&text).len(), 2, "{address}");
        let english = Language::parse("en").expect("a language");
        form.parts = vec![Part::Text([(english, text)].into()), Part::Form];
        form.brand.footer_links = vec![FooterLink {
            word: "Imprint".to_owned(),
            address: address.to_owned(),
        }];
        form.privacy = Some(address.to_owned());
        let page = Html::parse_document(&draw(&form, &Pictures::new(), "en"));
        let links = scraper::Selector::parse("a").expect("a selector");
        assert_eq!(page.select(&links).count(), 0, "{address}");
        let words: String = page.root_element().text().collect();
        assert!(
            words.contains("there") && !words.contains("Go"),
            "{address}"
        );
    }
}

#[test]
fn what_a_visitor_typed_comes_back_as_text() {
    let made_up = forms();
    let form = made_up
        .forms
        .iter()
        .find(|one| one.name == "ask-us")
        .expect("the form");
    let message = FieldId::parse("message").expect("a name");
    for attempt in ATTEMPTS {
        let mut form = form.clone();
        let text = format!("</textarea>{attempt}");
        form.sent = Some(vec![
            (message.to_string(), text.clone()),
            ("name".into(), text.clone()),
        ]);
        let sent = Sent::form(form.sent.clone().unwrap_or_default());
        assert_eq!(sent.typed("message"), Some(text.as_str()));
        let page = Html::parse_document(&draw(&form, &Pictures::new(), "en"));
        let area = scraper::Selector::parse("textarea").expect("a selector");
        let area = page.select(&area).next().expect("the field");
        assert_eq!(area.text().collect::<String>(), as_read(&text));
        let line = scraper::Selector::parse("#f-name").expect("a selector");
        let line = page.select(&line).next().expect("the field");
        assert_eq!(line.attr("value"), Some(as_read(&text).as_str()));
    }
}
