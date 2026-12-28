// SPDX-License-Identifier: Apache-2.0
//! The finished mail: the same bytes for the same person, nothing a value could break, and a mark that covers all of it.

use std::collections::BTreeMap;

use ever_pinler_approvals_api::{Fingerprint, PurposeKind};
use ever_pinler_core::language::Language;
use ever_pinler_templates_api::{
    Background, BrandValues, Colour, Condition, FieldName, FieldValue, Filling, FinishedMessage,
    FooterLink, GivenLink, GoesTo, Line, LinkTo, MissingField, NumberedLink, Part, PictureId,
    Piece, Style, TemplateText, VersionId, WhyMissing, Words, Written,
};
use uuid::Uuid;

use super::fixtures::{IN_BLOCKS, IN_MARKDOWN, file, hostile, names, template};
use super::footers::{below, boats, person, words};
use crate::{Draft, Mail, MailParts, NotFilled, NotReady, Parts, Picture, Theme, read};

const HALL: PictureId = PictureId(Uuid::from_u128(1));
const LOGO: PictureId = PictureId(Uuid::from_u128(2));
const LOGO_DARK: PictureId = PictureId(Uuid::from_u128(3));

fn field(name: &str) -> FieldName {
    FieldName::parse(name).expect("a field")
}

fn missing(name: &str, why: WhyMissing) -> MissingField {
    let field = field(name);
    MissingField { field, why }
}

fn kept(name: &str, width: u32, height: u32) -> Picture {
    let letter = if name == "hall" { "a" } else { "b" };
    Picture {
        address: format!("https://pictures.example.com/{name}.png"),
        bytes: Fingerprint::parse(letter.repeat(64)).expect("a fingerprint"),
        width,
        height,
    }
}

fn pictures() -> BTreeMap<PictureId, Picture> {
    BTreeMap::from([
        (HALL, kept("hall", 1200, 675)),
        (LOGO, kept("logo", 480, 120)),
        (LOGO_DARK, kept("logo-dark", 480, 120)),
    ])
}

fn colour(text: &str) -> Colour {
    Colour::parse(text).expect("a colour")
}

/// The kit of a boat builder, with every member filled in.
fn full() -> BrandValues {
    BrandValues {
        logo: Some(LOGO),
        logo_dark: Some(LOGO_DARK),
        main_colour: Some(colour("#0D6DFF")),
        main_colour_dark: Some(colour("#7FB2FF")),
        background: Background::Soft,
        legal_line: Some("Register number 000000".to_owned()),
        footer_line: Some("Boats that float.".to_owned()),
        footer_links: vec![FooterLink {
            word: "Imprint".to_owned(),
            address: "https://boats.example.com/imprint".to_owned(),
        }],
        ..boats()
    }
}

fn parts(text: TemplateText, purpose: PurposeKind, brand: BrandValues) -> MailParts {
    MailParts {
        text,
        language: Some(Language::parse("en").expect("a language")),
        purpose,
        footer: below(purpose, false, &brand),
        brand,
        faces: ["Trebuchet MS", "Tahoma", "sans-serif"]
            .map(str::to_owned)
            .into(),
        pictures: pictures(),
    }
}

fn mail(parts: MailParts) -> Mail {
    Mail::new(parts).expect("a mail")
}

/// Mail to a list, in the full look.
fn mail_of(text: TemplateText) -> Mail {
    mail(parts(text, PurposeKind::Marketing, full()))
}

fn text(body: &str) -> TemplateText {
    let written = Written::Markdown {
        subject: "Hello".to_owned(),
        preview: String::new(),
        body: body.to_owned(),
    };
    read(&written, &Parts::new()).expect("a text")
}

/// Somebody about whom everything is known.
fn ada() -> Filling {
    let names = names();
    let mut filling = person();
    for name in &names.values {
        let value = match name.as_str() {
            "contact.first_name" => "Ada",
            "membership.signed_up_month" => "May 2024",
            other => other.rsplit(['.', '_']).next().unwrap_or(other),
        };
        let value = FieldValue::Text(value.to_owned());
        filling.values.entry(field(name)).or_insert(value);
    }
    for name in &names.yes_or_no {
        filling.values.insert(field(name), FieldValue::YesNo(true));
    }
    for name in names
        .links
        .iter()
        .filter(|name| *name != "links.unsubscribe")
    {
        let link = GivenLink {
            address: format!("https://boats.example.com/{name}"),
            lets_in: name == "links.confirm",
        };
        filling.links.insert(field(name), link);
    }
    filling
}

fn finished(mail: &Mail, filling: &Filling) -> FinishedMessage {
    mail.finish(filling, None).expect("everything is known")
}

fn address(number: u16, link: &NumberedLink) -> String {
    match &link.goes_to {
        GoesTo::Page { address, .. } | GoesTo::LetsIn { address } => address.clone(),
        GoesTo::WayOut => format!("https://go.example.com/leave/{number}"),
    }
}

/// Every tag of a page, with its attributes.
fn tags(html: &str) -> Vec<&str> {
    let tags = html.split('<').skip(1);
    tags.map(|tag| tag.split('>').next().unwrap_or_default())
        .collect()
}

/// The words of a page, without its tags.
fn said(html: &str) -> Vec<String> {
    let body = html.split("<body").nth(1).unwrap_or_default();
    let pieces = body
        .split('<')
        .map(|piece| piece.split_once('>').map_or("", |(_, words)| words));
    let words: String = pieces.collect::<Vec<_>>().join(" ");
    let words = words
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    words.split_whitespace().map(str::to_owned).collect()
}

fn each_template() -> impl Iterator<Item = &'static str> {
    IN_MARKDOWN.into_iter().chain(IN_BLOCKS)
}

/// The purpose a template is for.
fn purpose_of(name: &str) -> PurposeKind {
    match name {
        "confirm" => PurposeKind::Service,
        "personal" => PurposeKind::Outreach,
        _ => PurposeKind::Marketing,
    }
}

/// A kit with little in it for half of the templates, and the full one for the others.
fn brand_of(name: &str) -> BrandValues {
    match name {
        "confirm" | "personal" | "inside" => boats(),
        "signs" => BrandValues {
            logo: Some(LOGO),
            main_colour: Some(colour("#FFD400")),
            ..boats()
        },
        _ => full(),
    }
}

/// The failure says each page that differs in full. After a change, look at them and put them into `fixtures/pages`.
#[test]
fn ten_templates_make_the_pages_that_are_stored() {
    let mut other = String::new();
    for name in each_template() {
        let mail = mail(parts(template(name), purpose_of(name), brand_of(name)));
        let made = finished(&mail, &ada());
        for (kind, page) in [("html", made.html(address)), ("txt", made.text(address))] {
            let path = format!("pages/{name}.{kind}");
            if page != file(&path) {
                other = format!("{other}\n=== {path}\n{page}");
            }
        }
        assert_eq!(finished(&mail, &ada()), made, "{name}: twice the same");
    }
    assert!(other.is_empty(), "these pages differ:{other}");
}

/// A mail program shows the line before everything else, also where it shows the beginning of a mail beside the subject.
#[test]
fn a_test_of_each_page_says_so_first() {
    for name in each_template() {
        let mail = mail(parts(template(name), purpose_of(name), brand_of(name)));
        let made = finished(&mail, &ada());
        let test = made.as_a_test();
        let (page, whole) = (test.html(address), made.html(address));
        assert_eq!(said(&page)[..2], ["Test", "mail"], "{name}");
        let (_, rest) = page.split_once(">Test mail</p>\n").expect(name);
        let before = whole.strip_suffix(rest).expect(name);
        let last = before.lines().last().unwrap_or_default();
        assert!(last.starts_with("<body "), "{name}: {last}");
        let with_the_line = format!("Test mail\n\n{}", made.text(address));
        assert_eq!(test.text(address), with_the_line, "{name}");
    }
}

#[test]
fn a_hostile_value_changes_no_tag_and_no_link() {
    let values = names().values;
    for name in each_template() {
        let mail = mail_of(template(name));
        let made = |field: &FieldName, value: &str| {
            let mut filling = ada();
            let value = FieldValue::Text(value.to_owned());
            filling.values.insert(field.clone(), value);
            finished(&mail, &filling)
        };
        for field in template(name).fields() {
            if !values.contains(field.as_str()) || field.as_str() == "contact.first_name" {
                continue;
            }
            let harmless = made(&field, "Ada");
            let (page, links) = (harmless.html(|_, _| String::new()), &harmless.parts().links);
            for value in hostile() {
                let made = made(&field, &value);
                let html = made.html(|_, _| String::new());
                assert_eq!(tags(&html), tags(&page), "{name}, {field}: {value:?}");
                assert_eq!(made.parts().links.len(), links.len());
                let numbers = |parts: &[Part]| {
                    let numbers = parts.iter().filter(|part| matches!(part, Part::Link(_)));
                    numbers.cloned().collect::<Vec<_>>()
                };
                assert_eq!(numbers(&made.parts().text), numbers(&harmless.parts().text));
            }
        }
    }
}

const PURPOSES: [PurposeKind; 4] = [
    PurposeKind::Service,
    PurposeKind::Marketing,
    PurposeKind::Outreach,
    PurposeKind::Reply,
];

/// A text that says the same words in every place a value can stand.
fn everywhere(words: &str) -> TemplateText {
    let written = Written::Markdown {
        subject: words.to_owned(),
        preview: words.to_owned(),
        body: format!(
            "# {words}\n\n{words}\n\n- {words}\n\n> {words}\n\n::: button https://example.com | {words}"
        ),
    };
    read(&written, &Parts::new()).expect("a text")
}

/// Most mail programs make a link of such a word by themselves, so a stranger could have our mail carry theirs.
#[test]
fn no_mail_carries_a_name_that_a_mail_program_makes_a_link_of() {
    let why = WhyMissing::LooksLikeAWebAddress;
    for name in ["first_name", "last_name", "name", "company"] {
        let name = format!("contact.{name}");
        let plain = everywhere(&format!("Hello {{{{ {name} }}}}"));
        let other = everywhere(&format!("Hello {{{{ {name} | default(\"you\") }}}}"));
        for purpose in PURPOSES {
            let made = |text: &TemplateText, value: &str| {
                let mut filling = ada();
                let value = FieldValue::Text(value.to_owned());
                filling.values.insert(field(&name), value);
                mail(parts(text.clone(), purpose, full())).finish(&filling, None)
            };
            for value in [
                "evil.example",
                "Ada https://evil.example/x",
                "ada@evil.example",
                "evil\u{200B}.example-",
                "\u{FF45}vil\u{2024}example",
                "www.evil",
            ] {
                let missing = Err(NotReady::Missing(vec![missing(&name, why)]));
                assert_eq!(made(&plain, value), missing, "{purpose:?}: {value}");
                let message = made(&other, value).expect("other words");
                let whole = format!("{message:?}");
                assert!(whole.contains("Hello you"), "{whole}");
                assert!(!whole.contains("vil"), "{purpose:?}: {whole}");
            }
            assert!(made(&plain, "Ada").is_ok(), "{purpose:?}");
        }
    }
}

/// A company that is really called like its site signs its own mails, in every place of them and below.
#[test]
fn a_company_called_like_a_site_signs_its_own_mails() {
    let own = ["sender.legal_name", "project.name"];
    let text = everywhere("From {{ sender.legal_name }} for {{ project.name }}");
    for purpose in PURPOSES {
        let brand = BrandValues {
            name: "Example.com".to_owned(),
            legal_name: Some("Example.com Ltd".to_owned()),
            ..full()
        };
        let mut filling = ada();
        for (name, value) in own.into_iter().zip(["Example.com Ltd", "Example.com"]) {
            let value = FieldValue::Text(value.to_owned());
            filling.values.insert(field(name), value);
        }
        let made = finished(&mail(parts(text.clone(), purpose, brand)), &filling);
        let words = "From Example.com Ltd for Example.com";
        assert_eq!(made.parts().subject, words);
        for whole in [made.text(address), made.html(address)] {
            assert!(whole.matches(words).count() >= 5, "{purpose:?}: {whole}");
            let footer = "Example.com is by Example.com Ltd, 1 Harbour Way, Exampletown";
            assert!(whole.contains(footer), "{purpose:?}: {whole}");
        }
    }
}

/// One person with an empty subject gets nothing, and it is no fault of the text.
#[test]
fn a_subject_that_says_nothing_for_somebody_stops_nobody_else() {
    let written = Written::Markdown {
        subject: "{% if contact.plan %}Your {{ contact.plan }}{% endif %}".to_owned(),
        preview: String::new(),
        body: "Hi.".to_owned(),
    };
    let text = read(&written, &Parts::new()).expect("a text");
    let mail = mail(parts(text, PurposeKind::Reply, boats()));
    let nothing = mail.finish(&Filling::default(), None);
    let missing = vec![missing("contact.plan", WhyMissing::Empty)];
    assert_eq!(nothing, Err(NotReady::Missing(missing)));
    let mut filling = Filling::default();
    let plan = FieldValue::Text("boat".to_owned());
    filling.values.insert(field("contact.plan"), plan);
    assert_eq!(finished(&mail, &filling).parts().subject, "Your boat");
}

/// Whoever sends reads what to change, so a field that has a value is never called empty.
#[test]
fn a_person_without_a_subject_is_told_why() {
    let only = "{% if contact.plan %}{{ contact.plan }}{% endif %}";
    let both = "{% if contact.plan %}{{ contact.plan }}{{ contact.city }}{% endif %}";
    let nobody_else = "{% if not contact.plan %}Hello{% endif %}";
    let (empty, no_subject) = (WhyMissing::Empty, WhyMissing::LeavesNoSubject);
    let like_a_site = WhyMissing::LooksLikeAWebAddress;
    let table = [
        (only, " ", "", vec![("contact.plan", empty)]),
        (
            only,
            "evil.example",
            "",
            vec![("contact.plan", like_a_site)],
        ),
        (nobody_else, "boat", "", vec![("contact.plan", no_subject)]),
        (
            both,
            "evil.",
            "example",
            vec![("contact.city", like_a_site), ("contact.plan", like_a_site)],
        ),
    ];
    for (subject, plan, city, expected) in table {
        let written = Written::Markdown {
            subject: subject.to_owned(),
            preview: String::new(),
            body: "Hi.".to_owned(),
        };
        let text = read(&written, &Parts::new()).expect(subject);
        let mail = mail(parts(text, PurposeKind::Reply, boats()));
        let mut filling = Filling::default();
        for (name, value) in [("contact.plan", plan), ("contact.city", city)] {
            let value = FieldValue::Text(value.to_owned());
            filling.values.insert(field(name), value);
        }
        let expected = expected.into_iter().map(|(name, why)| missing(name, why));
        let expected = Err(NotReady::Missing(expected.collect()));
        assert_eq!(mail.finish(&filling, None), expected, "{subject}, {plan}");
    }
}

#[test]
fn the_page_and_the_text_say_the_same() {
    for name in each_template() {
        let made = finished(&mail_of(template(name)), &ada());
        let text = made.text(address);
        // What a mail program shows beside the subject stands on the page alone, and nobody sees it there.
        let hidden = made.parts().preview.split_whitespace().count();
        for word in said(&made.html(address)).iter().skip(hidden) {
            assert!(
                text.contains(word.as_str()),
                "{name}: {word:?} is not in the text\n{text}"
            );
        }
        let addresses = made.parts().links.iter().zip(1..);
        for (link, number) in addresses {
            let address = address(number, link);
            let address = address.strip_prefix("mailto:").unwrap_or(&address);
            assert!(
                text.contains(address),
                "{name}: {address} is not in the text"
            );
        }
    }
}

#[test]
fn an_address_has_one_number_however_often_it_is_there() {
    let body = "[One](https://example.com/a), [two](https://example.com/b), [**th**ree](https://example.com/a) and \
                [help@example.com](mailto:help@example.com)\n\n::: button https://example.com/b | Start\n\n\
                See [example.com/a](https://example.com/a)";
    let made = finished(
        &mail(parts(text(body), PurposeKind::Reply, boats())),
        &ada(),
    );
    assert_eq!(made.parts().links.len(), 3);
    let text = made.text(|number, _| format!("<{number}>"));
    let expected =
        "One (<1>), two (<2>), three (<1>) and help@example.com\n\nStart: <2>\n\nSee <1>\n\n---\n";
    assert!(text.starts_with(expected), "{text}");
    let html = made.html(|number, _| format!("<{number}>"));
    assert_eq!(
        html.matches("<a href=").count(),
        6,
        "the two halves of a word are one link"
    );
}

#[test]
fn a_text_stays_a_text() {
    let body = "# Boats\n\nHi,\nthere\n\n1. one\n2. two\nlines\n\n> It never\n> leaked\n\n---\n\n\
                ::: columns\nleft\n::: next\nright\n::: end\n\n::: space 24";
    let made = finished(
        &mail(parts(text(body), PurposeKind::Reply, boats())),
        &ada(),
    );
    let expected = "Boats\n\nHi,\nthere\n\n1. one\n2. two\n   lines\n\n> It never\n> leaked\n\n---\n\nleft\n\nright\n\n\
                    ---\nAcme Boats is by Acme Boats Example Ltd, 1 Harbour Way, Exampletown\n";
    assert_eq!(made.text(address), expected);
}

#[test]
fn what_the_text_and_the_footer_lack_is_named_together() {
    let brand = BrandValues::named("Acme Boats".to_owned());
    let mail = mail(parts(
        text("Hi {{ contact.first_name }}"),
        PurposeKind::Marketing,
        brand,
    ));
    let missing = [
        "audience.name",
        "contact.first_name",
        "sender.legal_name",
        "sender.postal_address",
    ];
    let empty = missing.map(|name| self::missing(name, WhyMissing::Empty));
    assert_eq!(
        mail.finish(&Filling::default(), None),
        Err(NotReady::Missing(empty.to_vec()))
    );
}

#[test]
fn a_value_that_makes_the_subject_too_long_stops_this_message_only() {
    let written = Written::Markdown {
        subject: "News of {{ audience.name }}".to_owned(),
        preview: String::new(),
        body: "Hi".to_owned(),
    };
    let mail = mail_of(read(&written, &Parts::new()).expect("a text"));
    let named = |letters: usize| {
        let mut filling = ada();
        let name = FieldValue::Text("a".repeat(letters));
        filling.values.insert(field("audience.name"), name);
        mail.finish(&filling, None)
    };
    assert!(named(192).is_ok());
    assert_eq!(named(193), Err(NotReady::TooLong), "201 characters");
}

#[test]
fn a_mail_without_its_picture_is_refused() {
    let mut parts = parts(template("picture"), PurposeKind::Marketing, full());
    parts.pictures.retain(|id, _| *id == LOGO);
    let problem = Mail::new(parts).expect_err("two pictures are gone");
    let places = problem.errors.iter().map(|one| one.path.as_str());
    let expected = [HALL, LOGO_DARK].map(|id| format!("pictures.{id}"));
    assert_eq!(places.collect::<Vec<_>>(), expected);
}

/// One change of what a reader gets.
type Change = fn(&mut MailParts);

#[test]
fn one_letter_anywhere_gives_another_mark() {
    let all = || parts(template("picture"), PurposeKind::Marketing, full());
    let mark = |parts: MailParts| mail(parts).mark().clone();
    let first = mark(all());
    assert_eq!(mark(all()), first);
    let changes: [Change; 9] = [
        |parts| parts.language = None,
        |parts| parts.purpose = PurposeKind::Service,
        |parts| parts.text.subject = text("x").subject,
        |parts| parts.text.preview = text("x").subject,
        |parts| parts.text.body.blocks.truncate(2),
        |parts| parts.brand.name.push('.'),
        |parts| parts.brand.main_colour = None,
        |parts| {
            let mut sentences = words();
            sentences.why_marketing.push('!');
            let footer = crate::footer(&sentences, parts.purpose, false, &full());
            parts.footer = footer.expect("no unknown place");
        },
        |parts| {
            let other = Fingerprint::parse("c".repeat(64)).expect("a fingerprint");
            if let Some(picture) = parts.pictures.get_mut(&HALL) {
                picture.bytes = other;
            }
        },
    ];
    let mut marks = vec![first.clone()];
    for change in changes {
        let mut other = all();
        change(&mut other);
        marks.push(mark(other));
    }
    let every = marks.len();
    marks.sort();
    marks.dedup();
    assert_eq!(marks.len(), every);

    let mut moved = all();
    for picture in moved.pictures.values_mut() {
        picture.address.push_str("?v=2");
    }
    moved
        .pictures
        .insert(PictureId(Uuid::from_u128(9)), kept("hall", 1, 1));
    assert_eq!(mark(moved), first, "the same pictures at another address");
}

#[test]
fn a_message_says_what_it_was_made_of() {
    let version = VersionId(Uuid::from_u128(7));
    let mail = mail_of(text("Hi"));
    let made = mail.finish(&ada(), Some(version)).expect("a message");
    let parts = made.parts();
    assert_eq!(parts.mark, *mail.mark());
    assert_eq!(parts.version, Some(version));
    assert_eq!(parts.footer, PurposeKind::Marketing);
    assert_eq!(parts.language.as_ref().map(Language::as_str), Some("en"));
    assert!(made.has_a_way_out());
}

#[test]
fn a_preview_has_one_theme_whatever_the_screen_is_set_to() {
    let mail = mail_of(template("columns"));
    let page = |theme| {
        let preview = mail.preview(&ada(), Some(theme), address);
        preview.expect("a page").html
    };
    let (light, dark) = (page(Theme::Light), page(Theme::Dark));
    for page in [&light, &dark] {
        assert!(!page.contains("prefers-color-scheme"));
        assert_eq!(page.matches("<img").count(), 1, "one logo");
    }
    assert!(light.contains("color-scheme:light only") && light.contains("logo.png"));
    assert!(dark.contains("color-scheme:dark only") && dark.contains("logo-dark.png"));
    assert!(dark.contains("#7FB2FF") && !dark.contains("#0D6DFF"));
    let sent = finished(&mail, &ada()).html(address);
    assert!(sent.contains("prefers-color-scheme:dark"));
    assert_eq!(sent.matches("<img").count(), 2, "a logo for each theme");
    assert_eq!(said(&dark), said(&sent));
}

#[test]
fn a_preview_without_a_theme_is_what_is_sent() {
    let address =
        |number: u16, _: &NumberedLink| format!("https://acme.example/?a='1'&b=\"<{number}>\"");
    for name in ["columns", "picture", "signs", "welcome"] {
        let mail = mail_of(template(name));
        let sent = finished(&mail, &ada());
        let preview = mail.preview(&ada(), None, address).expect("a page");
        assert_eq!(preview.html, sent.html(address), "{name}");
        assert_eq!(preview.text, sent.text(address), "{name}");
        assert_eq!(
            (&preview.subject, &preview.preview),
            (&sent.parts().subject, &sent.parts().preview)
        );
    }
}

#[test]
fn a_text_that_is_not_finished_has_a_preview() {
    let mut unfinished = text("Hi {{ contact.first_name }}");
    unfinished.subject = Line::new();
    let mail = mail_of(unfinished);
    assert!(matches!(mail.finish(&ada(), None), Err(NotReady::Wrong(_))));
    let preview = mail.preview(&ada(), Some(Theme::Light), address);
    let preview = preview.expect("a page");
    assert_eq!(preview.subject, "");
    assert!(preview.html.contains("Hi Ada") && preview.text.starts_with("Hi Ada"));
    let nobody = Filling::default();
    let missing = mail.preview(&nobody, None, address).expect_err("a field");
    let NotFilled::Missing(missing) = missing else {
        unreachable!("a field is missing");
    };
    assert!(missing.contains(&self::missing("contact.first_name", WhyMissing::Empty)));
}

/// A language that nobody wrote the sentences for has no footer. Its texts can be looked at, and none goes out.
#[test]
fn a_mail_goes_out_only_with_words_below_it_and_a_link_to_leave_a_list() {
    let way_out = |text: &str| {
        Piece::Words(Words {
            text: text.to_owned(),
            style: Style {
                link: Some(LinkTo::Given(field("links.unsubscribe"))),
                ..Style::default()
            },
        })
    };
    let sometimes = Piece::When {
        condition: Condition::Known(field("contact.plan")),
        then: vec![way_out("Leave")],
        otherwise: Line::new(),
    };
    let elsewhere = Piece::Words(Words {
        text: "Leave".to_owned(),
        style: Style {
            link: Some(LinkTo::Given(field("links.confirm"))),
            ..Style::default()
        },
    });
    let footers = [
        (Vec::new(), false, false),
        (vec![Line::new(), vec![way_out(" ")]], false, false),
        (vec![vec![sometimes]], false, false),
        (vec![vec![elsewhere]], true, false),
        (vec![Line::new(), vec![way_out("Leave")]], true, true),
    ];
    for (footer, says_something, has_a_way_out) in footers {
        for purpose in PURPOSES {
            // A link in the text is no way out: whoever writes the text could take it away.
            let text = text("Hi. [Leave]({{ links.unsubscribe }})");
            let parts = MailParts {
                footer: footer.clone(),
                ..parts(text, purpose, boats())
            };
            let needs_a_link = matches!(purpose, PurposeKind::Marketing | PurposeKind::Outreach);
            let expected = if needs_a_link && !has_a_way_out {
                Some("has no link to leave the list")
            } else {
                (!says_something).then_some("is empty. It has to say who writes")
            };
            let refused = Mail::new(parts.clone()).err();
            let refused = refused.as_ref().map(|problem| &problem.errors[0]);
            assert!(refused.is_none_or(|one| one.path == "footer"));
            let said = refused.map(|one| one.message.as_str());
            assert_eq!(said, expected, "{purpose:?}");
            let seen = Draft::new(parts).expect("a look");
            assert!(seen.preview(&ada(), None, address).is_ok(), "{purpose:?}");
        }
    }
}

/// The signs behind such a name stay where the sentence has them.
#[test]
fn a_name_that_runs_against_the_text_has_a_wall_around_it() {
    let made = |language: &str, name: &str| {
        let text = everywhere("Hi {{ contact.first_name }}, 5 boats");
        let mut parts = parts(text, PurposeKind::Reply, boats());
        parts.language = Some(Language::parse(language).expect("a language"));
        let mut filling = ada();
        let name = FieldValue::Text(name.to_owned());
        filling.values.insert(field("contact.first_name"), name);
        finished(&mail(parts), &filling)
    };
    for (language, name) in [("en", "עדה"), ("en", "Ada עדה\u{2069}"), ("he", "Ada")] {
        let message = made(language, name);
        let name = name.trim_end_matches('\u{2069}');
        let walled = format!("Hi \u{2068}{name}\u{2069}, 5 boats");
        let parts = message.parts();
        assert_eq!((&parts.subject, &parts.preview), (&walled, &walled));
        assert_eq!(message.text(address).matches(&walled).count(), 5);
        let on_the_page = format!("Hi <bdi>{name}</bdi>, 5 boats");
        assert_eq!(message.html(address).matches(&on_the_page).count(), 5);
    }
    for (language, name) in [("en", "Ada"), ("en", "李"), ("he", "עדה")] {
        let whole = format!("{:?}", made(language, name));
        assert!(
            !whole.contains("<bdi>") && !whole.contains("u{2068}"),
            "{whole}"
        );
    }
}

#[test]
fn a_logo_without_one_for_the_dark_stands_on_a_light_plate_there() {
    let brand = BrandValues {
        logo: Some(LOGO),
        ..boats()
    };
    let mail = mail(parts(text("Hi"), PurposeKind::Marketing, brand));
    let page = |theme| {
        let preview = mail.preview(&ada(), Some(theme), address);
        preview.expect("a page").html
    };
    let dark = page(Theme::Dark);
    assert!(dark.contains("class=\"plate\"") && dark.contains("background-color:#FFFFFF"));
    let light = page(Theme::Light);
    assert!(!light.contains("border-radius"));
}

#[test]
fn a_language_from_the_right_turns_the_page() {
    let in_language = |language: &str| {
        let mut parts = parts(template("signs"), PurposeKind::Marketing, boats());
        parts.language = Some(Language::parse(language).expect("a language"));
        finished(&mail(parts), &ada()).html(address)
    };
    let (hebrew, german) = (in_language("he-IL"), in_language("de"));
    assert!(
        hebrew.contains("lang=\"he-IL\" dir=\"rtl\"") && hebrew.contains("border-right-width:3px")
    );
    assert!(german.contains("lang=\"de\" dir=\"ltr\"") && german.contains("border-left-width:3px"));
}

#[test]
fn what_stands_in_an_attribute_never_ends_it() {
    let mut parts = parts(template("picture"), PurposeKind::Marketing, full());
    parts.brand.name = "\"><script>alert('x')</script>".to_owned();
    for picture in parts.pictures.values_mut() {
        picture.address.push_str("\"><script>");
    }
    parts.faces.push("x\"><script>".to_owned());
    parts.footer.push(Line::new());
    let html = finished(&mail(parts), &ada()).html(|_, _| "\"><script>".to_owned());
    assert!(!html.contains("<script"), "{html}");
}
