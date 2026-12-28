// SPDX-License-Identifier: Apache-2.0
//! The lines below a text say why somebody gets it, how it stops and who writes, as the purpose asks for it.

use ever_pinler_approvals_api::PurposeKind;
use ever_pinler_templates_api::{
    Block, Blocks, BrandValues, Content, FieldName, FieldValue, Filling, FooterLink, GoesTo, Line,
    TemplateText,
};

use super::fill;
use crate::filled::{Filled, FilledBlock, FilledPiece};
use crate::{FooterWords, NotFilled, UnknownPlace, footer};

/// The sentences of a language that nobody speaks, so that no test asks for the wording of a real one.
pub(crate) fn words() -> FooterWords {
    FooterWords {
        who: "By {legal_name}, {postal_address}".to_owned(),
        who_with_name: "{name} is by {legal_name}, {postal_address}".to_owned(),
        why_service: "{address} was entered at {name}.".to_owned(),
        why_marketing: "You joined {audience}.".to_owned(),
        way_out: "Leave".to_owned(),
        write_back: "Write back to stop.".to_owned(),
        way_out_of_letters: "Or press".to_owned(),
    }
}

pub(crate) fn boats() -> BrandValues {
    BrandValues {
        legal_name: Some("Acme Boats Example Ltd".to_owned()),
        postal_address: Some("1 Harbour Way\nExampletown".to_owned()),
        ..BrandValues::named("Acme Boats".to_owned())
    }
}

pub(crate) fn person() -> Filling {
    let values = [
        ("contact.email", "ada@example.com"),
        ("audience.name", "News from the harbour"),
        ("address.where_from", "Your address stood on example.com."),
    ];
    let field = |name| FieldName::parse(name).expect("a field");
    let values = values.map(|(name, value)| (field(name), FieldValue::Text(value.to_owned())));
    Filling {
        values: values.into(),
        ..Filling::default()
    }
}

pub(crate) fn below(
    purpose: PurposeKind,
    about_a_membership: bool,
    brand: &BrandValues,
) -> Vec<Line> {
    footer(&words(), purpose, about_a_membership, brand).expect("every place is known")
}

/// What a person reads, a link with its address behind it.
fn read(lines: Vec<Line>, filling: &Filling) -> Result<Vec<String>, NotFilled> {
    let paragraph = |line| Block {
        when: None,
        content: Content::Text { line },
    };
    let text = TemplateText {
        subject: Line::new(),
        preview: Line::new(),
        body: Blocks::new(lines.into_iter().map(paragraph).collect()),
    };
    let Filled { blocks, .. } = fill(&text, filling)?;
    let lines = blocks.iter().map(|block| match block {
        FilledBlock::Text(line) => line.iter().map(piece).collect(),
        other => format!("{other:?}"),
    });
    Ok(lines.collect())
}

fn piece(piece: &FilledPiece) -> String {
    let FilledPiece::Words { text, link, .. } = piece else {
        return "/".to_owned();
    };
    match link {
        None => text.clone(),
        Some(GoesTo::WayOut) => format!("[{text}](way out)"),
        Some(GoesTo::Page { address, .. } | GoesTo::LetsIn { address }) => {
            format!("[{text}]({address})")
        }
    }
}

#[test]
fn each_purpose_has_its_lines() {
    let who = "Acme Boats is by Acme Boats Example Ltd, 1 Harbour Way, Exampletown";
    let entered = "ada@example.com was entered at Acme Boats.";
    let cases: [(PurposeKind, bool, &[&str]); 5] = [
        (PurposeKind::Service, false, &[entered, who]),
        (
            PurposeKind::Service,
            true,
            &[entered, "[Leave](way out)", who],
        ),
        (
            PurposeKind::Marketing,
            false,
            &["You joined News from the harbour.", "[Leave](way out)", who],
        ),
        (
            PurposeKind::Outreach,
            false,
            &[
                "Your address stood on example.com.",
                "Write back to stop. [Or press](way out)",
                who,
            ],
        ),
        (PurposeKind::Reply, false, &[who]),
    ];
    for (purpose, about_a_membership, expected) in cases {
        let lines = below(purpose, about_a_membership, &boats());
        let said = read(lines, &person()).expect("everything is known");
        assert_eq!(said, expected, "{purpose:?}");
    }
}

#[test]
fn a_mail_to_many_and_a_letter_need_to_say_who_writes() {
    let bare = BrandValues::named("Acme Boats".to_owned());
    let missing = |purpose, brand: &BrandValues| {
        let lines = below(purpose, false, brand);
        let missing = match read(lines, &Filling::default()) {
            Ok(_) => Vec::new(),
            Err(NotFilled::Missing(fields)) => fields,
            Err(NotFilled::TooLong) => unreachable!("a footer is short"),
        };
        let names = missing.iter().map(|one| one.field.to_string());
        names.collect::<Vec<_>>()
    };
    let who = ["sender.legal_name", "sender.postal_address"];
    let of_a_list = ["audience.name", who[0], who[1]];
    let of_a_letter = ["address.where_from", who[0], who[1]];
    assert_eq!(missing(PurposeKind::Marketing, &bare), of_a_list);
    assert_eq!(missing(PurposeKind::Outreach, &bare), of_a_letter);
    assert_eq!(missing(PurposeKind::Service, &bare), [""; 0]);
    assert_eq!(missing(PurposeKind::Reply, &bare), [""; 0]);
    let without_an_address = BrandValues {
        postal_address: None,
        ..boats()
    };
    let missing = missing(PurposeKind::Marketing, &without_an_address);
    assert_eq!(missing, [of_a_list[0], who[1]]);
}

#[test]
fn a_service_mail_says_what_is_known() {
    let known = |brand: &BrandValues| {
        let lines = below(PurposeKind::Service, false, brand);
        read(lines, &Filling::default()).expect("nothing is asked for")
    };
    let bare = BrandValues::named("Acme Boats".to_owned());
    assert_eq!(known(&bare), ["Acme Boats"]);
    let with_a_legal_name = BrandValues {
        postal_address: None,
        ..boats()
    };
    assert_eq!(known(&with_a_legal_name), ["Acme Boats Example Ltd"]);
    let of_one_name = BrandValues {
        name: "ACME boats example ltd".to_owned(),
        ..boats()
    };
    let who = "By Acme Boats Example Ltd, 1 Harbour Way, Exampletown";
    assert_eq!(known(&of_one_name), [who]);
}

#[test]
fn the_lines_of_the_kit_stand_below_the_others() {
    let link = |word: &str, address: &str| FooterLink {
        word: word.to_owned(),
        address: address.to_owned(),
    };
    let brand = BrandValues {
        legal_line: Some("Register number 000000".to_owned()),
        footer_line: Some("Boats that float.".to_owned()),
        footer_links: vec![
            link("Imprint", "https://boats.example.com/imprint"),
            link("Privacy", "https://boats.example.com/privacy"),
        ],
        ..boats()
    };
    let lines = below(PurposeKind::Reply, false, &brand);
    let said = read(lines, &Filling::default()).expect("nothing is asked for");
    let both = "[Imprint](https://boats.example.com/imprint) · [Privacy](https://boats.example.com/privacy)";
    assert_eq!(
        said[1..],
        ["Register number 000000", "Boats that float.", both]
    );
}

#[test]
fn a_value_of_the_kit_never_becomes_a_place() {
    let brand = BrandValues {
        name: "{audience} {address".to_owned(),
        ..boats()
    };
    let said = read(below(PurposeKind::Reply, false, &brand), &person());
    let who = "{audience} {address is by Acme Boats Example Ltd, 1 Harbour Way, Exampletown";
    assert_eq!(said.expect("everything is known"), [who]);
}

/// Leads to one sentence of a language.
type Sentence = fn(&mut FooterWords) -> &mut String;

/// Every sentence is somebody's turn once, with a place nobody knows and with a brace that is no place.
#[test]
fn a_sentence_with_a_place_nobody_fills_makes_no_footer() {
    let sentences: [(PurposeKind, Sentence); 8] = [
        (PurposeKind::Reply, |words| &mut words.who_with_name),
        (PurposeKind::Service, |words| &mut words.why_service),
        (PurposeKind::Service, |words| &mut words.way_out),
        (PurposeKind::Marketing, |words| &mut words.why_marketing),
        (PurposeKind::Marketing, |words| &mut words.way_out),
        (PurposeKind::Marketing, |words| &mut words.who_with_name),
        (PurposeKind::Outreach, |words| &mut words.write_back),
        (PurposeKind::Outreach, |words| &mut words.way_out_of_letters),
    ];
    for (purpose, sentence) in sentences {
        for wrong in [
            "From {nobody}",
            "From {}",
            "From {name",
            "From name}",
            "{name} } {name}",
        ] {
            let mut words = words();
            wrong.clone_into(sentence(&mut words));
            let refused = footer(&words, purpose, true, &boats());
            let sentence = wrong.to_owned();
            assert_eq!(refused, Err(UnknownPlace { sentence }), "{purpose:?}");
        }
    }
    let same_name = BrandValues {
        name: "Acme Boats Example Ltd".to_owned(),
        ..boats()
    };
    let mut words = words();
    words.who = "By {owner}".to_owned();
    let refused = footer(&words, PurposeKind::Reply, false, &same_name).expect_err("a place");
    let log = "a sentence of the footer has a place that nobody fills: By {owner}";
    assert_eq!(refused.to_string(), log);
}
