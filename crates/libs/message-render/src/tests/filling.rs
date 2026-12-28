// SPDX-License-Identifier: Apache-2.0
//! The values of a person go into a text as plain words, and what is missing is named at once.

use std::collections::BTreeMap;

use ever_pinler_templates_api::{
    FieldName, FieldValue, Filling, GivenLink, GoesTo, HTML_BYTES, MissingField, TEXT_BYTES,
    TemplateText, VALUE_LENGTH, WhyMissing, Written,
};

use super::fill;
use super::fixtures::{IN_BLOCKS, IN_MARKDOWN, hostile, names, template};
use crate::filled::{Filled, FilledBlock, FilledPiece};
use crate::{NotFilled, Parts, read};

fn field(name: &str) -> FieldName {
    FieldName::parse(name).expect("a field")
}

fn missing(names: &[&str]) -> NotFilled {
    let why = WhyMissing::Empty;
    let missing = names.iter().map(|name| MissingField {
        field: field(name),
        why,
    });
    NotFilled::Missing(missing.collect())
}

fn words(text: &str) -> FieldValue {
    FieldValue::Text(text.to_owned())
}

fn given(address: &str, lets_in: bool) -> GivenLink {
    let address = address.to_owned();
    GivenLink { address, lets_in }
}

/// Somebody about whom everything is known.
fn known() -> Filling {
    let names = names();
    let values = names
        .values
        .iter()
        .map(|name| (field(name), words("known")));
    let yes = names
        .yes_or_no
        .iter()
        .map(|name| (field(name), FieldValue::YesNo(true)));
    let links = names
        .links
        .iter()
        .filter(|name| *name != "links.unsubscribe");
    Filling {
        values: values.chain(yes).collect(),
        links: links
            .map(|name| (field(name), given("https://example.com/a", false)))
            .collect(),
        ..Filling::default()
    }
}

fn text(body: &str) -> TemplateText {
    let written = Written::Markdown {
        subject: "Hello".to_owned(),
        preview: String::new(),
        body: body.to_owned(),
    };
    read(&written, &Parts::new()).expect("a text")
}

fn with(values: &[(&str, FieldValue)]) -> Filling {
    let values = values
        .iter()
        .map(|(name, value)| (field(name), value.clone()));
    Filling {
        values: values.collect(),
        ..Filling::default()
    }
}

/// The words of each paragraph.
fn paragraphs(text: &TemplateText, filling: &Filling) -> Vec<String> {
    let filled = fill(text, filling).expect("everything is known");
    let blocks = filled.blocks.iter().map(|block| match block {
        FilledBlock::Text(line) => line.iter().map(piece).collect(),
        other => format!("{other:?}"),
    });
    blocks.collect()
}

fn piece(piece: &FilledPiece) -> &str {
    match piece {
        FilledPiece::Words { text, .. } => text,
        FilledPiece::Break => " / ",
    }
}

/// The same text with a sign in the place of one value, so that only what is around it is left to compare.
fn without(filled: Filled, value: &str) -> Filled {
    const SIGN: &str = "(value)";
    let in_one_line = value.replace(char::is_control, " ");
    let line = |line: Vec<FilledPiece>| {
        let pieces = line.into_iter().map(|piece| match piece {
            FilledPiece::Words {
                text,
                value: field,
                is_apart: _,
                bold,
                italic,
                link,
            } => FilledPiece::Words {
                text: if text == value { SIGN.to_owned() } else { text },
                value: field,
                is_apart: false,
                bold,
                italic,
                link: link.map(without_query),
            },
            FilledPiece::Break => FilledPiece::Break,
        });
        pieces.collect::<Vec<_>>()
    };
    Filled {
        subject: filled.subject.replace(&in_one_line, SIGN),
        preview: filled.preview.replace(&in_one_line, SIGN),
        blocks: each_line(filled.blocks, &line),
    }
}

/// A link that holds a value, without its query.
fn without_query(to: GoesTo) -> GoesTo {
    match to {
        GoesTo::Page {
            address,
            holds_a_value: true,
        } => GoesTo::Page {
            address: address.split('?').next().unwrap_or_default().to_owned(),
            holds_a_value: true,
        },
        other => other,
    }
}

fn each_line(
    blocks: Vec<FilledBlock>,
    change: &impl Fn(Vec<FilledPiece>) -> Vec<FilledPiece>,
) -> Vec<FilledBlock> {
    let blocks = blocks.into_iter().map(|block| match block {
        FilledBlock::Heading { size, line } => FilledBlock::Heading {
            size,
            line: change(line),
        },
        FilledBlock::Text(line) => FilledBlock::Text(change(line)),
        FilledBlock::Quote(line) => FilledBlock::Quote(change(line)),
        FilledBlock::List { numbered, items } => FilledBlock::List {
            numbered,
            items: items.into_iter().map(change).collect(),
        },
        FilledBlock::Button { line, to } => FilledBlock::Button {
            line: change(line),
            to: without_query(to),
        },
        FilledBlock::Columns(columns) => {
            let columns = columns.into_iter().map(|column| each_line(column, change));
            FilledBlock::Columns(columns.collect())
        }
        other => other,
    });
    blocks.collect()
}

/// How a value arrives: without the signs that nobody sees, and with a space for what cannot be shown.
fn arrives(value: &str) -> String {
    let value = value
        .replace("\r\n", "\n")
        .replace(['\u{202E}', '\u{200B}'], "");
    value.replace(['\u{0}', '\u{7}'], " ")
}

#[test]
fn a_hostile_value_changes_nothing_around_it() {
    let values = names().values;
    for name in IN_MARKDOWN.iter().chain(&IN_BLOCKS) {
        let text = template(name);
        for field in text.fields() {
            // A name is looked at more closely, in a test of its own.
            if !values.contains(field.as_str()) || field.as_str() == "contact.first_name" {
                continue;
            }
            let filled = |value: &str| {
                let mut filling = known();
                filling.values.insert(field.clone(), words(value));
                let filled = fill(&text, &filling).expect("everything is known");
                without(filled, &arrives(value))
            };
            let harmless = filled("Ada");
            for value in hostile() {
                assert_eq!(filled(&value), harmless, "{name}, {field}: {value:?}");
            }
        }
    }
}

/// The names of a person are the only values that a stranger writes and everybody reads.
const NAMES: [&str; 4] = ["first_name", "last_name", "name", "company"];

/// Whether a text with this value goes out as it is, and what it says with other words and a condition.
fn is_shown(field: &str, value: &str) -> Result<(), WhyMissing> {
    let says = |body: String| fill(&text(&body), &with(&[(field, words(value))]));
    let other = says(format!(
        "Hi {{{{ {field} | default(\"you\") }}}}{{% if {field} %}}!{{% endif %}}"
    ));
    let other = format!("{:?}", other.expect("other words").blocks);
    let is_known = other.contains("\"!\"");
    assert_eq!(other.contains("\"you\""), !is_known, "{field}: {value:?}");
    let plain = says(format!("Hi {{{{ {field} }}}}."));
    assert_eq!(plain.is_ok(), is_known, "{field}: {value:?}");
    match plain {
        Ok(_) => Ok(()),
        Err(NotFilled::Missing(missing)) => Err(missing[0].why),
        Err(NotFilled::TooLong) => unreachable!("a short text"),
    }
}

#[test]
fn a_name_with_a_web_address_in_it_counts_as_missing() {
    let hidden = hostile();
    let hidden = hidden.iter().filter(|name| name.contains("example.com"));
    let sites = [
        "evil.example",
        "Ada evil.example",
        "https://192.0.2.1",
        "Call 192.0.2.1 now",
        "://evil",
        "WWW.evil",
        "www.\u{fc}ber",
        "Evil.TEST",
        "Ada (evil.example/x)",
        "ada@evil.example",
        "Boats.example",
        "evil.example.",
        "evil.example-",
        "-evil.example",
        "evil.example-Ada",
        "evil.example.5",
        "evil.example5",
        "evil.example_x",
        "x.evil.example,",
        "t.co",
        "J.Berlin",
        "\u{43f}\u{440}\u{438}\u{43c}\u{435}\u{440}.\u{440}\u{444}",
        "evil.xn--p1ai",
        "evil\u{3002}example",
        "evil\u{FF61}example",
        "evil\u{FF0E}example",
        "evil\u{2024}example",
        "evil\u{FE52}example",
        "\u{FF45}\u{FF56}\u{FF49}\u{FF4C}.\u{FF43}\u{FF4F}\u{FF4D}",
        "https\u{FF1A}\u{FF0F}\u{FF0F}evil",
        "evil\u{200B}.example",
        "ev\u{AD}il.exam\u{2060}ple",
        "evil.\u{200D}example",
        "boats.co.kg",
        "co.kg/evil",
        "ada@co.kg",
        "Look at pte.ltd",
        "Acme Co.Ltd.",
    ];
    for site in sites.into_iter().chain(hidden.map(String::as_str)) {
        for name in NAMES {
            let why = is_shown(&format!("contact.{name}"), site);
            assert_eq!(why, Err(WhyMissing::LooksLikeAWebAddress), "{site:?}");
        }
    }
}

#[test]
fn a_name_with_a_dot_stays_a_name() {
    for value in [
        "Ada",
        "Dr. Ada",
        "J.Smith",
        "J. R. Smith",
        "J.R. Smith",
        "A.B.Miller",
        "Ph.D",
        "St. John's",
        "St.Gallen",
        "Node.js",
        "Ada...",
        "Ada... com",
        "Ada.",
        ".Ada",
        "M\u{fc}ller-Meier",
        "Boats 3.14",
        "Boats 1.2.3",
        "Acme Co., Ltd.",
        "Acme Pte. Ltd.",
        "Boats GmbH & Co.KG",
        "Boats GmbH&Co.KG",
        "S.p.A.",
        "U.S.A.",
        "<b>**Ada**</b>",
        "A/B & C",
        "Studio 54, 2024",
        "\u{639}\u{644}\u{6cc}\u{200C}\u{631}\u{636}\u{627}",
    ] {
        for name in NAMES {
            assert_eq!(
                is_shown(&format!("contact.{name}"), value),
                Ok(()),
                "{value:?}"
            );
        }
    }
}

#[test]
fn a_name_is_no_message_and_no_phone_number() {
    let long = "a".repeat(81);
    let sentence = "Your parcel waits. Pay the fee today and call the number that you find on the back of the card";
    for value in [long.as_str(), sentence] {
        assert_eq!(is_shown("contact.name", value), Err(WhyMissing::TooLong));
        assert_eq!(is_shown("contact.custom.wish", value), Ok(()));
    }
    let hidden = format!("{}{}", "a".repeat(80), "\u{200B}".repeat(9));
    assert_eq!(is_shown("contact.name", &hidden), Ok(()));
    for number in [
        "Call 555 01 00",
        "+1 (555) 010-0199",
        "555.010.0199",
        "\u{665}\u{665}\u{665}\u{660}\u{661}\u{660}\u{660}",
    ] {
        let why = is_shown("contact.company", number);
        assert_eq!(why, Err(WhyMissing::HoldsANumber), "{number}");
        assert_eq!(is_shown("contact.custom.order", number), Ok(()));
    }
    assert_eq!(is_shown("contact.company", "Boats 555-010"), Ok(()));
}

/// Neither value is an address, and what a reader sees is one.
#[test]
fn what_stands_side_by_side_is_looked_at_once_more() {
    let refused = |body: &str, values: &[(&str, &str)], names: &[&str]| {
        let values: Vec<_> = values
            .iter()
            .map(|(name, one)| (*name, words(one)))
            .collect();
        let why = WhyMissing::LooksLikeAWebAddress;
        let missing = names.iter().map(|name| MissingField {
            field: field(name),
            why,
        });
        let filled = fill(&text(body), &with(&values));
        assert_eq!(filled, Err(NotFilled::Missing(missing.collect())), "{body}");
    };
    let (first, last) = ("contact.first_name", "contact.last_name");
    let two = [(first, "evil."), (last, "example")];
    refused(
        "{{ contact.first_name }}{{ contact.last_name }}",
        &two,
        &[first, last],
    );
    refused(
        "Hi **{{ contact.first_name }}**{{ contact.last_name }}!",
        &two,
        &[first, last],
    );
    let two = [(first, "https:/"), (last, "/evil")];
    refused(
        "{{ contact.first_name }}{{ contact.last_name }}",
        &two,
        &[first, last],
    );
    // A dot of the template, and one of the values of whoever sends.
    refused(
        "Hi {{ contact.first_name }}.It is time.",
        &[(first, "Ada")],
        &[first],
    );
    refused("www.{{ contact.first_name }}", &[(first, "evil")], &[first]);
    refused(
        "https://{{ contact.first_name }}",
        &[(first, "evil")],
        &[first],
    );
    let own = [(first, "evil."), ("project.name", "example")];
    refused("{{ contact.first_name }}{{ project.name }}", &own, &[first]);

    let apart = with(&[(first, words("Ada.")), (last, words("Berlin"))]);
    for body in [
        "{{ contact.first_name }} {{ contact.last_name }}",
        "{{ contact.first_name }}\n{{ contact.last_name }}",
        "- {{ contact.first_name }}\n- {{ contact.last_name }}",
        "{{ contact.last_name }}, see boats.example or https://boats.example/{{ contact.first_name }}",
        "{{ contact.first_name | default(\"you\") }}{% if contact.plan %}{{ contact.last_name }}{% endif %}",
    ] {
        assert!(fill(&text(body), &apart).is_ok(), "{body}");
    }
    let other =
        "{{ contact.first_name | default(\"you\") }}{{ contact.last_name | default(\"\") }}";
    assert_eq!(paragraphs(&text(other), &apart), ["you"]);
}

/// The name of a field says who wrote its value. A company that is really called "Example.com" signs its own mails.
#[test]
fn whoever_sends_may_be_called_like_a_site_and_nobody_else() {
    let shown = |name: &str| {
        let filling = with(&[(name, words("Example.com"))]);
        fill(&text(&format!("From {{{{ {name} }}}}.")), &filling).is_ok()
    };
    for own in [
        "sender.legal_name",
        "sender.postal_address",
        "project.name",
        "project.website",
        "audience.name",
        "audience.product",
        "audience.from_name",
    ] {
        assert!(shown(own), "{own}");
    }
    // The last two came with a form or a list, whatever they are called there.
    for of_others in [
        "contact.company",
        "contact.name",
        "contact.website",
        "contact.custom.city",
    ] {
        assert!(!shown(of_others), "{of_others}");
    }
    let address = with(&[("contact.email", words("ada@example.com"))]);
    assert!(fill(&text("For {{ contact.email }}."), &address).is_ok());
}

/// In an address of our own the name is letters behind a question mark, and leads nowhere.
#[test]
fn a_name_like_a_site_may_stand_in_the_query_of_a_link() {
    let site = with(&[("contact.company", words("evil.example"))]);
    let link = "[Look](https://acme.example/?for={{ contact.company }})";
    let filled = fill(&text(link), &site).expect("a link");
    assert!(format!("{filled:?}").contains("https://acme.example/?for=evil.example"));
}

#[test]
fn everything_that_is_missing_is_named_at_once_and_only_where_it_shows() {
    let text = text(
        "Hi {{ contact.first_name }} of {{ contact.company }}, [see](https://example.com/?a={{ contact.plan }}).\n\n\
         {% if membership.late %}Since {{ membership.month }}.{% else %}In {{ membership.year }}.{% endif %}\n\n\
         [Yes]({{ links.confirm }})\n\n[Leave]({{ links.unsubscribe }})",
    );
    let expected = [
        "contact.company",
        "contact.first_name",
        "contact.plan",
        "links.confirm",
        "membership.year",
    ];
    let blank = with(&[("contact.company", words(" \n"))]);
    assert_eq!(fill(&text, &blank), Err(missing(&expected)));
}

#[test]
fn an_empty_value_has_other_words_or_leaves_the_person_out() {
    let other = text("Hi {{ contact.first_name | default(\"there\") }}.");
    assert_eq!(paragraphs(&other, &with(&[])), ["Hi there."]);
    let known = with(&[("contact.first_name", words("Ada"))]);
    assert_eq!(paragraphs(&other, &known), ["Hi Ada."]);
    let nothing = text("Hi{{ contact.first_name | default(\"\") }}.");
    assert_eq!(paragraphs(&nothing, &with(&[])), ["Hi."]);
    let out = text("Hi {{ contact.first_name | leave_out }}.");
    let name = missing(&["contact.first_name"]);
    assert_eq!(fill(&out, &with(&[])), Err(name.clone()));
    let yes = with(&[("contact.first_name", FieldValue::YesNo(true))]);
    assert_eq!(fill(&out, &yes), Err(name), "a yes is no word");
}

#[test]
fn a_value_without_a_character_to_see_is_empty() {
    let hello =
        text("{% if contact.first_name %}Hi {{ contact.first_name }}.{% else %}Hi.{% endif %}");
    let subject = Written::Markdown {
        subject: "Hi{% if contact.first_name %}, {{ contact.first_name }}{% endif %}".to_owned(),
        preview: String::new(),
        body: "Hi.".to_owned(),
    };
    let subject = read(&subject, &Parts::new()).expect("a text");
    let plain = text("Hi {{ contact.first_name }}.");
    let unseen = "\u{200B}\u{2060}\u{FEFF}\u{AD}\u{200E}\u{3164}\u{2800}\u{115F}\u{1160}\u{FFA0}\u{202E}\u{200D}\u{2028}\u{FE0F}";
    let alone = unseen.chars().map(String::from);
    let together = ["", " \t", unseen, "\u{2060} \u{3164}"].map(str::to_owned);
    for nothing in alone.chain(together) {
        let nothing = nothing.as_str();
        let person = with(&[("contact.first_name", words(nothing))]);
        assert_eq!(paragraphs(&hello, &person), ["Hi."], "{nothing:?}");
        let missing = Err(missing(&["contact.first_name"]));
        assert_eq!(fill(&plain, &person), missing, "{nothing:?}");
        let filled = fill(&subject, &person).expect("a text");
        assert_eq!(filled.subject, "Hi", "{nothing:?}");
    }
    let between = "\u{645}\u{6CC}\u{200C}\u{62E}\u{648}\u{627}\u{647}\u{645}";
    for seen in [between, "\u{1F468}\u{200D}\u{1F33E}", "."] {
        let person = with(&[("contact.first_name", words(seen))]);
        assert_eq!(paragraphs(&hello, &person), [format!("Hi {seen}.")]);
    }
}

#[test]
fn a_text_that_gets_too_long_with_its_values_stops_there() {
    let long = with(&[("audience.name", words(&"a".repeat(VALUE_LENGTH)))]);
    let fits = TEXT_BYTES / VALUE_LENGTH;
    let one = "{{ audience.name }} ";
    assert!(fill(&text(&one.repeat(fits - 1)), &long).is_ok());
    let too_long = Err(NotFilled::TooLong);
    assert_eq!(fill(&text(&one.repeat(fits + 1)), &long), too_long);
    let short = with(&[("audience.name", words("Ada"))]);
    assert!(fill(&text(&one.repeat(fits + 1)), &short).is_ok());
    let link = "[a](https://example.com/?a={{ audience.name }}) ";
    let links = text(&link.repeat(HTML_BYTES / VALUE_LENGTH + 1));
    assert_eq!(fill(&links, &long), too_long);
    let written = Written::Markdown {
        subject: "{{audience.name}}".repeat(fits + 1),
        preview: String::new(),
        body: "Hi.".to_owned(),
    };
    let subject = read(&written, &Parts::new()).expect("a text");
    assert_eq!(fill(&subject, &long), too_long);
}

#[test]
fn a_condition_asks_for_a_value_and_a_no_is_none() {
    let text = text(
        "x{% if a.b %} known{% endif %}{% if not a.b %} not known{% endif %}{% if a.b is yes %} yes{% endif %}",
    );
    let table = [
        (None, "x not known"),
        (Some(words(" ")), "x not known"),
        (Some(FieldValue::YesNo(false)), "x not known"),
        (Some(words("no")), "x known"),
        (Some(FieldValue::YesNo(true)), "x known yes"),
    ];
    for (value, expected) in table {
        let values: Vec<_> = value.iter().map(|value| ("a.b", value.clone())).collect();
        assert_eq!(paragraphs(&text, &with(&values)), [expected], "{value:?}");
    }
}

#[test]
fn what_says_nothing_for_a_person_is_left_out_with_its_line() {
    let body = "{% if a.b %}Only sometimes.{% endif %}\n\n- {% if a.b %}one{% endif %}\n- two\n\n\
                {% if a.b %}\n- three\n{% endif %}\n\none\n{% if a.b %}two{% endif %}\nthree";
    let nobody = fill(&text(body), &with(&[])).expect("everything is known");
    assert_eq!(nobody.blocks.len(), 2, "{:?}", nobody.blocks);
    assert!(matches!(&nobody.blocks[0], FilledBlock::List { items, .. } if items.len() == 1));
    let FilledBlock::Text(line) = &nobody.blocks[1] else {
        unreachable!("{:?}", nobody.blocks);
    };
    assert_eq!(line.iter().map(piece).collect::<String>(), "one / three");
    let somebody = with(&[("a.b", words("known"))]);
    let somebody = fill(&text(body), &somebody).expect("everything is known");
    assert_eq!(somebody.blocks.len(), 4);
}

#[test]
fn a_link_says_where_it_leads_and_whether_it_holds_a_value() {
    let body = "[a](https://example.com/?b=1&for={{ contact.name }}#top) [b]({{ links.confirm }}) [c]({{ links.shop }}) \
                [d]({{ links.unsubscribe }}) [e](https://example.com/)";
    let mut filling = with(&[("contact.name", words("Ada & Tom#?=/"))]);
    filling.links = BTreeMap::from([
        (
            field("links.confirm"),
            given("https://example.com/confirm/x", true),
        ),
        (
            field("links.shop"),
            given("https://example.com/shop", false),
        ),
    ]);
    let filled = fill(&text(body), &filling).expect("everything is known");
    let [FilledBlock::Text(line)] = filled.blocks.as_slice() else {
        unreachable!("{:?}", filled.blocks);
    };
    let links = line.iter().filter_map(|piece| match piece {
        FilledPiece::Words { link, .. } => link.clone(),
        FilledPiece::Break => None,
    });
    let page = |address: &str, holds_a_value| GoesTo::Page {
        address: address.to_owned(),
        holds_a_value,
    };
    let expected = [
        page(
            "https://example.com/?b=1&for=Ada+%26+Tom%23%3F%3D%2F#top",
            true,
        ),
        GoesTo::LetsIn {
            address: "https://example.com/confirm/x".to_owned(),
        },
        page("https://example.com/shop", false),
        GoesTo::WayOut,
        page("https://example.com/", false),
    ];
    assert_eq!(links.collect::<Vec<_>>(), expected);
}

#[test]
fn a_subject_stays_one_line_whatever_a_name_holds() {
    let written = Written::Markdown {
        subject: "For {{ audience.from_name }}".to_owned(),
        preview: "{{ audience.from_name }}".to_owned(),
        body: "{{ audience.from_name }}".to_owned(),
    };
    let text = read(&written, &Parts::new()).expect("a text");
    let name = "Ada\r\nBcc: tom.berg@example.com\u{202E}\u{2067}";
    let filling = with(&[("audience.from_name", words(name))]);
    let filled = fill(&text, &filling).expect("everything is known");
    assert_eq!(filled.subject, "For Ada Bcc: tom.berg@example.com");
    assert_eq!(filled.preview, "Ada Bcc: tom.berg@example.com");
    assert_eq!(
        paragraphs(&text, &filling),
        ["Ada\nBcc: tom.berg@example.com"]
    );
}
