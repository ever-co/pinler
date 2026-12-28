// SPDX-License-Identifier: Apache-2.0
//! What MDX would read as code, and what it would not. There is no MDX compiler for Rust here: the tests of the old API
//! compile the same texts, and hold the same pairs of a text and what is written for it.

use crate::article::{Article, Tool};
use crate::file::{FileDetails, FileExtension, article_file, mdx_safe};

/// Texts that end where a block can start.
const BEFORE_A_BLOCK: [&str; 15] = [
    "",
    "Text.\n\n",
    "## Heading\n",
    "Heading\n---\n",
    "- one\n- two\n\n",
    "> quote\n\n",
    "| a | b |\n|---|---|\n| 1 | 2 |\n\n",
    "Text.\n\n***\n",
    "```js\nconst a = 1;\n```\n",
    "- ```js\n  const a = 1;\n",
    "- one\n\n  ```js\n",
    "- ```js\n\n",
    "1. one\n   - ~~~\n     a\n\n\n",
    "```js\nconst a = 1;\n    ```\n",
    "[^1]: note\n",
];

#[test]
fn a_line_that_starts_like_a_module_becomes_text() {
    for before in BEFORE_A_BLOCK {
        for line_end in ["\n", "\r\n", "\r"] {
            let before = before.replace('\n', line_end);
            for (line, text) in [
                ("export controls changed", "&#101;xport controls changed"),
                ("import duties rose", "&#105;mport duties rose"),
            ] {
                let written = mdx_safe(&format!("{before}{line}{line_end}more")).unwrap();
                assert_eq!(written, format!("{before}{text}{line_end}more"));
            }
        }
    }
}

#[test]
fn a_line_inside_a_block_keeps_its_bytes() {
    for markdown in [
        "```js\nimport a from \"b\";\n\nexport default a;\n```",
        "~~~\nexport PATH=/opt/bin\n~~~",
        "Goods we\nimport from abroad",
        "Title\n===\n---\nHeading\n---\n\n```js\nexport default a;\n```",
        "Run `a\nexport b` now",
        "exported goods\n\nExport controls\n\nimport\n\n - import x",
    ] {
        assert_eq!(mdx_safe(markdown).unwrap(), markdown);
    }
}

/// The MDX file of an article with a mini-tool, from its text.
fn file_with_tool(markdown: &str, extension: FileExtension) -> String {
    let tool = Tool {
        title: "Calculator".to_owned(),
        html: "<p>1</p>".to_owned(),
        height: 200,
    };
    let article = Article {
        title: "Trade",
        slug: "trade",
        meta_description: "Rules",
        markdown,
        sources: &[],
        cover: None,
        tool: Some(&tool),
    };
    let details = FileDetails {
        language: "en",
        date: "2026-12-08T10:00:00.000Z",
        updated: None,
        url: None,
    };
    article_file(&article, &details, extension).unwrap()
}

#[test]
fn a_line_behind_the_tool_becomes_text_only_in_mdx() {
    let markdown = "Opening.\n\nexport controls changed";
    let mdx = file_with_tool(markdown, FileExtension::Mdx);
    assert!(mdx.ends_with("</figure>\n\n&#101;xport controls changed\n"));
    let md = file_with_tool(markdown, FileExtension::Md);
    assert!(md.ends_with("</figure>\n\nexport controls changed\n"));
}

/// MDX takes code that opens before the tool to go on behind it.
#[test]
fn code_around_the_tool_hides_no_line() {
    let markdown = "Opening\n    ```\nmore\n\n```\nexport controls changed";
    let mdx = file_with_tool(markdown, FileExtension::Mdx);
    assert!(
        mdx.ends_with("```\n&#101;xport controls changed\n"),
        "{mdx}"
    );
}

/// Text beside code that a line alone does not show, and what is written for it.
const BESIDE_CODE: [(&str, &str); 13] = [
    ("`{a} | b`\n--|--\nc | d", "`\\{a\\} | b`\n--|--\nc | d"),
    (
        "`a` | b\n--|--\n`{c | d}` | e\n===",
        "`a` | b\n--|--\n`\\{c | d\\}` | e\n===",
    ),
    (
        "- one\n\nText\n10. ```\n{b}",
        "- one\n\nText\n10. ```\n\\{b\\}",
    ),
    (
        "- ```js\n  a({ b });\n  ```\n\nA chair costs {price}.",
        "- ```js\n  a({ b });\n  ```\n\nA chair costs \\{price\\}.",
    ),
    (
        "- one\n\n  ```\n  {a}\n\n- {b}",
        "- one\n\n  ```\n  {a}\n\n- \\{b\\}",
    ),
    ("```\n{a}\n    ```\n{b}", "```\n{a}\n    ```\n\\{b\\}"),
    (
        "Run `a\nb` with {price} and `{c}`.",
        "Run `a\nb` with \\{price\\} and `{c}`.",
    ),
    ("Run `{a}\n{b}` now", "Run `\\{a\\}\n\\{b\\}` now"),
    (
        "| a | b |\n|---|---|\n| `{c | d}` | e |",
        "| a | b |\n|---|---|\n| `\\{c | d\\}` | e |",
    ),
    (
        "Already \\{price\\} and \\<b>.",
        "Already \\{price\\} and \\<b>.",
    ),
    ("Not \\\\{price} yet", "Not \\\\\\{price\\} yet"),
    (
        "See https://example.com/a<b>.",
        "See https://example.com/a \\<b>.",
    ),
    (
        "See https://example.com/a\\<b>.",
        "See https://example.com/a \\<b>.",
    ),
];

#[test]
fn text_beside_code_is_escaped() {
    for (markdown, written) in BESIDE_CODE {
        assert_eq!(mdx_safe(markdown).unwrap(), written);
    }
}

/// Without the extensions of GitHub this is no note, so no code opens in it.
#[test]
fn code_keeps_its_bytes_below_what_is_only_a_note_for_github() {
    for markdown in ["[^1]: ```\n- \n`{b}`\n===", "[^1]: ```\n===\n  `{b}`\n- "] {
        assert_eq!(mdx_safe(markdown).unwrap(), markdown);
    }
}

#[test]
fn the_text_around_the_tool_is_escaped_and_the_tool_is_not() {
    let markdown = "Opening \\{a\\}.\n\n- ```js\n  b\n  ```\n\nA chair costs {price}.";
    let mdx = file_with_tool(markdown, FileExtension::Mdx);
    assert!(
        mdx.contains("\n\nOpening \\{a\\}.\n\n<figure className="),
        "{mdx}"
    );
    assert!(mdx.contains(" height={200} "), "{mdx}");
    let end = "/></figure>\n\n- ```js\n  b\n  ```\n\nA chair costs \\{price\\}.\n";
    assert!(mdx.ends_with(end), "{mdx}");
}
