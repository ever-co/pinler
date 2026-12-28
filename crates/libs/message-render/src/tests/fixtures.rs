// SPDX-License-Identifier: Apache-2.0
//! The made-up templates, the names they may use, and the values nobody should be able to do harm with.

use std::collections::BTreeSet;

use ever_pinler_templates_api::{Content, LinkTo, Piece, TemplateText, Written};
use serde::Deserialize;

use super::outline::outline;
use crate::{Parts, read};

pub(crate) const IN_MARKDOWN: [&str; 7] = [
    "applicant",
    "confirm",
    "from-the-app",
    "inside",
    "signs",
    "waitlist",
    "welcome",
];
pub(crate) const IN_BLOCKS: [&str; 3] = ["columns", "personal", "picture"];

/// Every name a text of a list may use.
#[derive(Debug, Deserialize)]
pub(crate) struct Names {
    pub(crate) values: BTreeSet<String>,
    pub(crate) yes_or_no: BTreeSet<String>,
    pub(crate) links: BTreeSet<String>,
}

/// The files in `fixtures`, built in, because this library opens none.
macro_rules! fixtures {
    ($($name:literal,)*) => {
        &[$(($name, include_str!(concat!("../../fixtures/", $name)))),*]
    };
}

const FILES: &[(&str, &str)] = fixtures![
    "hostile.json",
    "variables.json",
    "parts/footer.md",
    "markdown/applicant.md",
    "markdown/confirm.md",
    "markdown/from-the-app.md",
    "markdown/inside.md",
    "markdown/signs.md",
    "markdown/waitlist.md",
    "markdown/welcome.md",
    "blocks/columns.json",
    "blocks/personal.json",
    "blocks/picture.json",
    "pages/applicant.html",
    "pages/applicant.txt",
    "pages/columns.html",
    "pages/columns.txt",
    "pages/confirm.html",
    "pages/confirm.txt",
    "pages/from-the-app.html",
    "pages/from-the-app.txt",
    "pages/inside.html",
    "pages/inside.txt",
    "pages/personal.html",
    "pages/personal.txt",
    "pages/picture.html",
    "pages/picture.txt",
    "pages/signs.html",
    "pages/signs.txt",
    "pages/waitlist.html",
    "pages/waitlist.txt",
    "pages/welcome.html",
    "pages/welcome.txt",
];

/// A file of `fixtures`, whatever ends its lines on this computer.
pub(crate) fn file(name: &str) -> String {
    let found = FILES.iter().find(|(path, _)| *path == name);
    found.expect(name).1.replace("\r\n", "\n")
}

pub(crate) fn names() -> Names {
    serde_json::from_str(&file("variables.json")).expect("names")
}

pub(crate) fn hostile() -> Vec<String> {
    serde_json::from_str(&file("hostile.json")).expect("texts")
}

/// A template in Markdown: the subject, the preview, an empty line, and the text. One without a preview has the empty line
/// right behind its subject.
fn in_markdown(name: &str) -> Written {
    let text = file(&format!("markdown/{name}.md"));
    let (subject, rest) = text.split_once('\n').expect("a subject");
    let (preview, body) = match rest.strip_prefix('\n') {
        Some(body) => ("", body),
        None => rest.split_once("\n\n").expect("a text"),
    };
    Written::Markdown {
        subject: subject.to_owned(),
        preview: preview.to_owned(),
        body: body.to_owned(),
    }
}

pub(crate) fn template(name: &str) -> TemplateText {
    let written = if IN_BLOCKS.contains(&name) {
        let text = file(&format!("blocks/{name}.json"));
        Written::Blocks(serde_json::from_str(&text).expect("blocks"))
    } else {
        in_markdown(name)
    };
    let parts = Parts::from([("footer".to_owned(), file("parts/footer.md"))]);
    read(&written, &parts).expect(name)
}

/// The links that come with a filling and that these pieces lead to.
fn given_in(line: &[Piece], found: &mut BTreeSet<String>) {
    for piece in line {
        let style = match piece {
            Piece::Words(words) => &words.style,
            Piece::Field(field) => &field.style,
            Piece::Break => continue,
            Piece::When {
                then, otherwise, ..
            } => {
                given_in(then, found);
                given_in(otherwise, found);
                continue;
            }
        };
        if let Some(LinkTo::Given(name)) = &style.link {
            found.insert(name.to_string());
        }
    }
}

fn given_of(text: &TemplateText) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for block in &text.body.blocks {
        match &block.content {
            Content::Text { line } | Content::Quote { line } | Content::Heading { line, .. } => {
                given_in(line, &mut found);
            }
            Content::Button {
                to: LinkTo::Given(name),
                ..
            } => {
                found.insert(name.to_string());
            }
            Content::List { items, .. } => {
                for item in items {
                    given_in(item, &mut found);
                }
            }
            _ => {}
        }
    }
    found
}

#[test]
fn the_templates_use_every_name_of_the_list_and_no_other() {
    let names = names();
    let texts = IN_MARKDOWN.map(template);
    let fields = texts.iter().flat_map(TemplateText::fields);
    let fields: BTreeSet<String> = fields.map(|field| field.to_string()).collect();
    let known: BTreeSet<String> = names.values.union(&names.yes_or_no).cloned().collect();
    assert_eq!(fields, known);
    let given: BTreeSet<String> = texts.iter().flat_map(given_of).collect();
    assert_eq!(given, names.links);
}

#[test]
fn the_templates_in_blocks_are_right_and_name_only_what_is_known() {
    let names = names();
    for name in IN_BLOCKS {
        for field in template(name).fields() {
            let field = field.to_string();
            let is_known = names.values.contains(&field) || names.yes_or_no.contains(&field);
            assert!(is_known, "{name}: {field}");
        }
    }
}

#[test]
fn a_letter_with_every_kind_of_condition_becomes_these_blocks() {
    let hello = "[contact.first_name: Hello {contact.first_name}, | Hello,]";
    let welcome = [
        hello,
        "You are on the list for {audience.name}. We write when a boat is ready, and not before.",
        "[membership.late_welcome] You signed up[membership.source_site:  on {membership.source_site} | ] in {membership.signed_up_month}, so this letter is late. We are sorry.",
        "Our boats are built by four people in one hall.",
        "[membership.edition_interest] You asked about our {membership.edition_interest} boats. Those come first.",
        "[membership.intent_demo] You also asked for a trip on the water. Answer with a day that suits you.",
        "Tom / Acme Boats · <a https://boats.example.com>boats.example.com</a>",
        "---",
        "{footer.reason} <a {links.unsubscribe}>{footer.unsubscribe_label}</a>, one click.",
        "{sender.legal_name} · {sender.postal_address}",
    ];
    assert_eq!(outline(&template("welcome")), welcome);
    let inside = [
        "[membership.imported] You were here before.",
        "[membership.imported] [membership.late_welcome: That was in {membership.signed_up_month}. | ]",
        "[membership.imported] [membership.source_site: You came from {membership.source_site}. | ]",
        "[membership.imported] [membership.source_site:  | We do not know where you came from.]",
        "<a https://boats.example.com/yours?colour=blue#deck +name={contact.first_name}>Your boat</a> is [membership.edition_interest: <b>{membership.edition_interest}</b> | <b>not chosen</b>].",
    ];
    assert_eq!(outline(&template("inside"))[..5], inside);
}

#[test]
fn a_page_with_every_sign_becomes_these_blocks() {
    let signs = [
        "# Boats for {contact.first_name|you}",
        "## Three kinds",
        "- <b>Small</b> ones, for the lake ; <i>Large</i> ones, for the sea ; [membership.role: One for a {membership.role} | One for everybody]",
        "1. Choose a boat ; Come to the hall",
        "> It never leaked. Not once.",
        "[not membership.role] ## Nothing chosen yet",
        "[not membership.role] (See all boats) -> https://boats.example.com/all",
        "[yes membership.from_app] - Your list is in the app",
        "---",
        "A star is *, and {{ this }} is no field.",
    ];
    assert_eq!(outline(&template("signs")), signs);
}

#[test]
fn there_are_forty_hostile_values_and_no_two_are_alike() {
    let hostile = hostile();
    let different: BTreeSet<&String> = hostile.iter().collect();
    assert_eq!((hostile.len(), different.len()), (40, 40));
    assert!(hostile.iter().all(|value| !value.trim().is_empty()));
}
