// SPDX-License-Identifier: Apache-2.0
//! Very long lines: the server answers soon, with the output or with a sentence for the person.

use std::time::{Duration, Instant};

use crate::article::{Article, Tool};
use crate::file::{FileDetails, FileExtension, article_file};
use crate::html::{HtmlOptions, article_html};
use crate::markdown::cost;
use crate::work::{TooLongError, Work};

/// The longest article there is, in characters.
const LONGEST: usize = 200_000;
/// How long all outputs of one text may take. The server needs about three seconds for the slowest of these texts, and a
/// build for tests is about fifteen times slower. The rest is room for a busy computer.
const LONGEST_WAIT: Duration = Duration::from_secs(180);
/// How often a text can be read for one MDX file.
const READINGS: usize = 9;

/// A text of one line as long as an article can be.
fn one_line(part: &str) -> String {
    part.chars().cycle().take(LONGEST).collect()
}

fn file(
    markdown: &str,
    extension: FileExtension,
    tool: Option<&Tool>,
) -> Result<String, TooLongError> {
    let article = Article {
        title: "Long",
        slug: "long",
        meta_description: "",
        markdown,
        sources: &[],
        cover: None,
        tool,
    };
    let details = FileDetails {
        language: "en",
        date: "2026-12-23T10:00:00.000Z",
        updated: None,
        url: None,
    };
    article_file(&article, &details, extension)
}

/// Every output of a text, with and without a mini-tool. Each has to come in time.
fn outputs(markdown: &str) -> Vec<Result<String, TooLongError>> {
    let tool = Tool {
        title: "Calculator".to_owned(),
        html: "<p>1</p>".to_owned(),
        height: 200,
    };
    let mut made = Vec::new();
    for tool in [None, Some(&tool)] {
        let options = HtmlOptions {
            tool,
            ..HtmlOptions::default()
        };
        let start = Instant::now();
        made.push(article_html(markdown, &options));
        made.push(file(markdown, FileExtension::Md, tool));
        made.push(file(markdown, FileExtension::Mdx, tool));
        let waited = start.elapsed();
        let begins = &markdown[..20];
        assert!(waited < LONGEST_WAIT, "{begins:?} took {waited:?}");
    }
    made
}

/// The time grows with the marks and not with the length, so a line of words is no trouble.
#[test]
fn a_long_line_of_words_is_written() {
    for part in ["The price is {b} or 5 < 6, as ever. ", "word"] {
        for output in outputs(&one_line(part)) {
            assert!(output.unwrap().len() > LONGEST, "{part:?}");
        }
    }
}

#[test]
fn a_long_line_of_marks_is_refused_by_its_number() {
    for part in [
        "**a** b ",
        "*a* {b} ",
        "_a_ ",
        "~a~ ",
        "[",
        "[a](/b) ",
        "![a](/b) ",
        "[a](/b (c ",
        "`a` ",
        "<b>",
        "a@b.test ",
        "| a ",
        "> ",
        "- ",
        "1. ",
    ] {
        let line = one_line(part);
        let markdown = format!("Opening.\r\n\r\n{line}\r\n\r\nThe end.");
        let html = article_html(&markdown, &HtmlOptions::default());
        assert_eq!(html, Err(TooLongError::Line { line: 3 }), "{part:?}");
        let mdx = file(&markdown, FileExtension::Mdx, None);
        assert!(mdx.is_err() || !markdown.contains(['{', '<']), "{part:?}");
    }
}

/// Many lines, each a list in a list in a list and so on.
#[test]
fn deep_lines_are_refused_soon() {
    for (depth, lines) in [(1_900, 52), (60, 300)] {
        let line = "- ".repeat(depth) + "a {b}\n";
        let made = outputs(&line.repeat(lines));
        // The second one is a file that holds the text as it is.
        for place in [0, 2, 3, 4, 5] {
            let refused = Err(TooLongError::Line { line: 1 });
            assert_eq!(made[place], refused, "{depth} deep, output {place}");
        }
    }
}

#[test]
fn a_refusal_says_what_to_do() {
    let html = |markdown: &str| article_html(markdown, &HtmlOptions::default());
    let sentence = |markdown: &str| html(markdown).unwrap_err().to_string();
    assert_eq!(
        sentence(&one_line("**a** b ")),
        "Line 1 is too long for the formatting in it. Break it into shorter paragraphs with an empty line between them."
    );
    let table = format!(
        "A table:\n\n| a | b |\n|---|---|\n{}",
        "| 1 | 2 |\n".repeat(9_000)
    );
    assert_eq!(
        sentence(&table),
        "Lines 3 to 9004 are too much for one paragraph, list or table. Break them into smaller ones with an empty line \
         between them."
    );
    assert_eq!(
        sentence(&"- a\n".repeat(40_000)),
        "This article has 40000 lines, which is too many. Split it into several articles."
    );
}

/// What an article can hold at the most without being odd. An MDX file is read again and again.
#[test]
fn large_articles_have_room() {
    let paragraph =
        "Some words with **bold** and [a link](https://example.com/a), `code` too. ".repeat(6);
    let row = "| [Name](https://example.com/a) | **5** | `a` | _yes_ |\n";
    for text in [
        format!("{paragraph}\n\n").repeat(LONGEST / paragraph.len()),
        format!("| a | b | c | d |\n|---|---|---|---|\n{}", row.repeat(400)),
        "- [Name](https://example.com/a): what **it** does\n".repeat(2_000),
        "1. [Name](https://example.com/a): what **it** does\n".repeat(2_000),
        format!(
            "```js\n{}```\n",
            "  call(a[1], b * 2, { c: `d` });\n".repeat(2_500)
        ),
        "- a\n  - b\n    - c\n      - d\n".repeat(700),
        "> A quote with *emphasis* in it.\n>\n".repeat(1_500),
        "words ".repeat(LONGEST / 6),
    ] {
        let work = Work::new();
        let begins = &text[..20];
        let room = (0..READINGS).all(|_| work.allows(&text));
        assert!(room, "{begins:?} costs {}", cost(&text).whole());
    }
}
