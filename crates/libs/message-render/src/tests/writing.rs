// SPDX-License-Identifier: Apache-2.0
//! Blocks become Markdown, and the same blocks come of it again.

use ever_pinler_templates_api::{
    Blocks, Content, Line, LinkTo, MARKDOWN_LENGTH, Piece, Style, TemplateText, Words, Written,
};

use super::fixtures::{IN_BLOCKS, IN_MARKDOWN, template};
use super::made::Maker;
use crate::{NoMarkdown, Parts, read, read_draft, tidy, to_markdown};

fn body_of(written: &Written) -> &str {
    let Written::Markdown { body, .. } = written else {
        unreachable!("only Markdown is written")
    };
    body
}

fn again(written: &Written) -> TemplateText {
    let read = read(written, &Parts::new());
    read.unwrap_or_else(|wrong| unreachable!("{wrong:?}\n{}", body_of(written)))
}

fn text_of(blocks: Vec<Content>) -> TemplateText {
    TemplateText {
        subject: words("Hello", &Style::default()),
        preview: Line::new(),
        body: Blocks::new(blocks.into_iter().map(Into::into).collect()),
    }
}

fn words(text: &str, style: &Style) -> Line {
    let (text, style) = (text.to_owned(), style.clone());
    vec![Piece::Words(Words { text, style })]
}

fn markdown(body: &str) -> TemplateText {
    again(&Written::Markdown {
        subject: "Hello".to_owned(),
        preview: String::new(),
        body: body.to_owned(),
    })
}

/// How a text is written that somebody wrote this way.
fn rewritten(body: &str) -> String {
    let written = to_markdown(&markdown(body)).expect("Markdown");
    body_of(&written).to_owned()
}

#[test]
fn two_hundred_made_texts_come_back_as_they_were() {
    let mut maker = Maker::new(2_807);
    for number in 0..200 {
        let text = maker.text();
        assert_eq!(text.check(), Ok(()), "{number}");
        let written = to_markdown(&text).unwrap_or_else(|_| unreachable!("{number}: {text:#?}"));
        assert_eq!(
            again(&written),
            tidy(text),
            "{number}\n{}",
            body_of(&written)
        );
    }
}

#[test]
fn every_template_comes_back_as_it_was() {
    for name in IN_MARKDOWN.into_iter().chain(IN_BLOCKS) {
        let text = template(name);
        let written = to_markdown(&text).expect(name);
        assert_eq!(again(&written), tidy(text), "{name}");
        // Nobody needs quotes for words like these.
        let quotes = body_of(&written).matches("{{ \"").count();
        assert_eq!(quotes, 0, "{name}\n{}", body_of(&written));
    }
}

/// What a person wrote in the usual way is written in the same way again.
#[test]
fn a_usual_text_keeps_its_form() {
    let body = "# Boats for {{ contact.first_name | default(\"you\") }}\n\n\
        1. is no list here, and 2 * 3 is 6\n\n\
        Hi {% if contact.first_name %}**{{ contact.first_name }}**{% elif contact.company %}*you* at {{ contact.company }}{% else %}there{% endif %},\n\
        we build boats: [see all](https://example.com/all?colour=blue&name={{ contact.first_name }}#top).\n\n\
        - one\n- **two**: a snake_case word\n\n\
        * three\n\n\
        1. first\n2. second\n\n\
        > It never leaked.\n> Not once.\n\n\
        ---\n\n\
        {% if membership.late %}\n## Late\n\nWe are sorry.\n{% else %}\n::: space 24\n{% endif %}\n\n\
        ::: button https://example.com/start | Start **now**\n\n\
        ::: columns\n::: picture 01890c5a-7d2e-7b1c-9f00-000000000001 | Two people | https://example.com\n\
        ::: next\nWords\n\n{% if contact.first_name %}\nMore\n{% endif %}\n::: end\n\n\
        ::: personal opening | their work | 2\nWe build boats.\n::: end";
    let body = body
        .replace("1. is no", "1\\. is no")
        .replace("2 * 3", "2 \\* 3");
    assert_eq!(rewritten(&body), body);
}

#[test]
fn another_way_to_write_it_becomes_the_same_form() {
    let table = [
        ("* one\n* two", "- one\n- two"),
        ("### Small", "## Small"),
        ("__a__ and _b_", "**a** and *b*"),
        ("a  \nb", "a\nb"),
        (
            "[Start](https://example.com)",
            "::: button https://example.com | Start",
        ),
        (
            "{% if a.b %}One.\n\n{% endif %}{% if a.b %}Two.\n\n{% endif %}",
            "{% if a.b %}\nOne.\n\nTwo.\n{% endif %}",
        ),
        ("{{ \"One\" }} {{ \"*two*\" }}", "One \\*two\\*"),
    ];
    for (body, expected) in table {
        assert_eq!(rewritten(body), expected);
    }
}

#[test]
fn what_a_sign_would_change_is_kept_by_quotes() {
    let bold = Style {
        bold: true,
        ..Style::default()
    };
    let plain = Style::default();
    let line = [
        words("a", &plain),
        words("(b)", &bold),
        words("c ", &plain),
        words(" d ", &bold),
    ];
    let to_a_page = Style {
        link: Some(LinkTo::Address {
            address: "https://example.com".to_owned(),
            values: Vec::new(),
        }),
        ..Style::default()
    };
    let table = [
        (
            line.concat(),
            "a**{{ \"\" }}(b){{ \"\" }}**c **{{ \" \" }}d{{ \" \" }}**",
        ),
        (words("  a", &plain), "{{ \"  \" }}a"),
        (words("{", &plain), "{{ \"{\" }}"),
        (words("{{ a.b }} {% if", &plain), "{\\{ a.b }} {\\% if"),
        (
            words("See", &to_a_page),
            "[See](https://example.com){{ \"\" }}",
        ),
        (
            vec![Piece::Break, Piece::Break],
            "{{ \"\" }}\n{{ \"\" }}\n{{ \"\" }}",
        ),
    ];
    for (line, expected) in table {
        let text = text_of(vec![Content::Text { line }]);
        let written = to_markdown(&text).expect("Markdown");
        assert_eq!(body_of(&written), expected);
        assert_eq!(read_draft(&written, &Parts::new()), Ok(tidy(text)));
    }
}

/// A text somebody only began has a form as well.
#[test]
fn a_draft_with_gaps_comes_back_as_it_was() {
    let nowhere = LinkTo::Address {
        address: String::new(),
        values: Vec::new(),
    };
    let text = TemplateText {
        subject: Line::new(),
        ..text_of(vec![
            Content::Text { line: Line::new() },
            Content::List {
                numbered: false,
                items: Vec::new(),
            },
            Content::Button {
                line: Line::new(),
                to: nowhere,
            },
            Content::Columns {
                columns: vec![Vec::new(), Vec::new()],
            },
        ])
    };
    assert_eq!(text.check_draft(), Ok(()));
    let written = to_markdown(&text).expect("Markdown");
    let expected = "{{ \"\" }}\n\n-\n\n::: button  |\n\n::: columns\n::: next\n::: end";
    assert_eq!(body_of(&written), expected);
    assert_eq!(read_draft(&written, &Parts::new()), Ok(tidy(text)));
    assert!(read(&written, &Parts::new()).is_err());
}

/// What is written here can always be read. A text with more fields than Markdown may have is written in blocks alone.
#[test]
fn a_text_over_a_limit_of_markdown_has_no_form_in_it() {
    let paragraph = markdown(&"{{ a.b }} ".repeat(100)).body.blocks.remove(0);
    let with_fields = |hundreds: usize| {
        let mut text = markdown("Hi.");
        text.body = Blocks::new(vec![paragraph.clone(); hundreds]);
        text
    };
    let most = with_fields(10);
    let written = to_markdown(&most).expect("a thousand fields");
    assert_eq!(again(&written), tidy(most));
    assert_eq!(to_markdown(&with_fields(11)), Err(NoMarkdown));
}

#[test]
fn a_text_over_the_length_of_markdown_has_no_form_in_it() {
    let long = Content::Text {
        line: words(&"a".repeat(20_000), &Style::default()),
    };
    let text = text_of(vec![long; 10]);
    assert_eq!(text.check(), Ok(()));
    let found = to_markdown(&text);
    assert_eq!(found, Err(NoMarkdown));
    assert_eq!(
        NoMarkdown.to_string(),
        "This text is too long for Markdown. Change it in blocks."
    );
    let short = text_of(vec![Content::Text {
        line: words(&"a".repeat(20_000), &Style::default()),
    }]);
    assert!(20_000 < MARKDOWN_LENGTH && to_markdown(&short).is_ok());
}
