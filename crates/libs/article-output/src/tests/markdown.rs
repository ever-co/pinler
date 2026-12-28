// SPDX-License-Identifier: Apache-2.0
//! Forms of Markdown the recorded cases do not hold, with the HTML the old library gave for them.

use crate::html::{HtmlOptions, article_html, tool_offset};
use crate::work::Work;

/// Checks the HTML of each text.
fn assert_html(cases: &[(&str, &str)]) {
    for (markdown, html) in cases {
        let written = article_html(markdown, &HtmlOptions::default()).unwrap();
        assert_eq!(written, *html, "the HTML of {markdown:?}");
    }
}

/// Text right below a table is a row, whatever it starts with.
#[test]
fn text_below_a_table_is_one_more_row() {
    assert_html(&[
        (
            "| a | b |\n|---|---|\n| 1 | 2 |\n*Source: a study*",
            "<table>\n<thead>\n<tr>\n<th>a</th>\n<th>b</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>1</td>\n<td>2</td>\n</tr>\n<tr>\n<td><em>Source: a study</em></td>\n<td></td>\n</tr>\n</tbody>\n</table>",
        ),
        (
            "a | b\n--- | ---\n**c** | 1\n`d` | 2\n#5 | 3",
            "<table>\n<thead>\n<tr>\n<th>a</th>\n<th>b</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td><strong>c</strong></td>\n<td>1</td>\n</tr>\n<tr>\n<td><code>d</code></td>\n<td>2</td>\n</tr>\n<tr>\n<td>#5</td>\n<td>3</td>\n</tr>\n</tbody>\n</table>",
        ),
    ]);
}

/// A head without a bar in front can start with what could start another block. The last two are no tables.
#[test]
fn a_table_starts_with_any_text() {
    assert_html(&[
        (
            "**Plan** | Price\n--- | ---\nFree | $0",
            "<table>\n<thead>\n<tr>\n<th><strong>Plan</strong></th>\n<th>Price</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>Free</td>\n<td>$0</td>\n</tr>\n</tbody>\n</table>",
        ),
        (
            "id | name\n:-- | --:\n1 | a\n`id` | b",
            "<table>\n<thead>\n<tr>\n<th align=\"left\">id</th>\n<th align=\"right\">name</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td align=\"left\">1</td>\n<td align=\"right\">a</td>\n</tr>\n<tr>\n<td align=\"left\"><code>id</code></td>\n<td align=\"right\">b</td>\n</tr>\n</tbody>\n</table>",
        ),
        (
            "Text\n`a` | b |\n--|--|\nc",
            "<p>Text</p>\n<table>\n<thead>\n<tr>\n<th><code>a</code></th>\n<th>b</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>c</td>\n<td></td>\n</tr>\n</tbody>\n</table>",
        ),
        (
            "- _a_\n  |--|\n  b",
            "<ul>\n<li>\n<table>\n<thead>\n<tr>\n<th><em>a</em></th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>b</td>\n</tr>\n</tbody>\n</table>\n</li>\n</ul>",
        ),
        (
            "> email | $x\n> --|--\n> a\n\n{a}\n:-",
            "<blockquote>\n<table>\n<thead>\n<tr>\n<th>email</th>\n<th>$x</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>a</td>\n<td></td>\n</tr>\n</tbody>\n</table>\n</blockquote>\n<table>\n<thead>\n<tr>\n<th align=\"left\">{a}</th>\n</tr>\n</thead>\n</table>",
        ),
        (
            "id | $x\n--|--\n===\nc",
            "<table>\n<thead>\n<tr>\n<th>id</th>\n<th>$x</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>===</td>\n<td></td>\n</tr>\n<tr>\n<td>c</td>\n<td></td>\n</tr>\n</tbody>\n</table>",
        ),
        (
            "`a | b`\n:-|-:\n- ",
            "<table>\n<thead>\n<tr>\n<th align=\"left\">`a</th>\n<th align=\"right\">b`</th>\n</tr>\n</thead>\n</table>\n<ul>\n<li></li>\n</ul>",
        ),
        (
            "_a_ | b\n|--|--|\n|--|--|\nc",
            "<table>\n<thead>\n<tr>\n<th><em>a</em></th>\n<th>b</th>\n</tr>\n</thead>\n<tbody>\n<tr>\n<td>--</td>\n<td>--</td>\n</tr>\n<tr>\n<td>c</td>\n<td></td>\n</tr>\n</tbody>\n</table>",
        ),
        ("#1 | b\n--|--|--\nc", "<p>#1 | b\n--|--|--\nc</p>"),
        ("`a` | b\n    --|--", "<p><code>a</code> | b\n--|--</p>"),
    ]);
}

/// A line with bars behind a list or a quote does not count in with the head of the next table.
#[test]
fn a_table_behind_a_list_is_a_table() {
    assert_html(&[
        (
            "- a\n| 1 | 2 |\n## b\n| c | d |\n|---|---|",
            "<ul>\n<li>a\n| 1 | 2 |</li>\n</ul>\n<h2>b</h2>\n<table>\n<thead>\n<tr>\n<th>c</th>\n<th>d</th>\n</tr>\n</thead>\n</table>",
        ),
        (
            "> a\n| 1 | 2 |\n\n| c | d |\n|---|---|",
            "<blockquote>\n<p>a\n| 1 | 2 |</p>\n</blockquote>\n<table>\n<thead>\n<tr>\n<th>c</th>\n<th>d</th>\n</tr>\n</thead>\n</table>",
        ),
        (
            "> - a | b |\n\n| a |\n|---|\n",
            "<blockquote>\n<ul>\n<li>a | b |</li>\n</ul>\n</blockquote>\n<table>\n<thead>\n<tr>\n<th>a</th>\n</tr>\n</thead>\n</table>\n",
        ),
        (
            "- a\n| b | c |\n<br />\n<br>\nd\n",
            "<ul>\n<li>a\n| b | c |\n&lt;br /&gt;</li>\n</ul>\n&lt;br&gt;\nd\n",
        ),
        (
            "- a\n| b | c |\n|---|---|\n# h\n| c | d |\n|---|---|\n- g\n",
            "<ul>\n<li>a\n| b | c |\n|---|---|</li>\n</ul>\n<h1>h</h1>\n<table>\n<thead>\n<tr>\n<th>c</th>\n<th>d</th>\n</tr>\n</thead>\n</table>\n<ul>\n<li>g</li>\n</ul>\n",
        ),
        (
            "> a |\n<br />\n| b | c |\n|---|---|\n",
            "<blockquote>\n<p>a |</p>\n&lt;br /&gt;\n</blockquote>\n<table>\n<thead>\n<tr>\n<th>b</th>\n<th>c</th>\n</tr>\n</thead>\n</table>\n",
        ),
        (
            "-\ta\n   - b\n\n    c\n| d | e |\n|---|---|\n",
            "<ul>\n<li>a</li>\n<li>b</li>\n</ul>\n<pre><code>c\n</code></pre>\n<table>\n<thead>\n<tr>\n<th>d</th>\n<th>e</th>\n</tr>\n</thead>\n</table>\n",
        ),
    ]);
}

/// A `#` that starts or ends the text of a heading is no mark.
#[test]
fn a_heading_keeps_the_number_sign_of_its_text() {
    assert_html(&[
        ("## #1 reason", "<h2>#1 reason</h2>"),
        ("## Learn C # #", "<h2>Learn C #</h2>"),
    ]);
}

/// A tab is as wide as the columns it reaches over.
#[test]
fn tabs_count_as_columns() {
    assert_html(&[
        (">\ttext", "<blockquote>\n<p>text</p>\n</blockquote>"),
        ("-\ta\n  - b", "<ul>\n<li>a</li>\n<li>b</li>\n</ul>"),
        ("-\ta\n\n  b", "<ul>\n<li>a</li>\n</ul>\n<p>b</p>"),
        (
            "1.\ta\n\n\tb",
            "<ol>\n<li>\n<p>a</p>\n<p>b</p>\n</li>\n</ol>",
        ),
        (
            "1) a\n<br>\n```js\n\n-\t1. b\n```js",
            "<ol>\n<li>a\n&lt;br&gt;</li>\n</ol>\n<pre><code class=\"language-js\">\n-\t1. b\n```js\n</code></pre>\n",
        ),
    ]);
}

/// A line can end the first paragraph behind a list only when it could end any other.
#[test]
fn a_line_behind_a_list_starts_no_list_from_another_number() {
    assert_html(&[
        (
            "- a\n\nIn\n2027. More",
            "<ul>\n<li>a</li>\n</ul>\n<p>In\n2027. More</p>",
        ),
        ("- a\n\nb\n    c", "<ul>\n<li>a</li>\n</ul>\n<p>b\nc</p>"),
        (
            "- a\n\n[b]: /b\n10. c",
            "<ul>\n<li>a</li>\n</ul>\n<p>10. c</p>",
        ),
    ]);
}

/// The first line of code that ends a list is a block of its own.
#[test]
fn code_behind_a_list_keeps_its_first_line_apart() {
    assert_html(&[
        (
            "   - a\n\n    b\n\n    c\n2. d",
            "<ul>\n<li>a</li>\n</ul>\n<pre><code>b\n</code></pre>\n<pre><code>c\n</code></pre>\n<p>2. d</p>",
        ),
        (
            "   - a\n\n    b\n2. d",
            "<ul>\n<li>a</li>\n</ul>\n<pre><code>b\n</code></pre>\n<ol start=\"2\">\n<li>d</li>\n</ol>",
        ),
    ]);
}

/// Code without a closing fence ends with its list item, and the next item stays in the right list.
#[test]
fn open_code_in_a_list_ends_with_its_item() {
    assert_html(&[
        (
            "- ```\n  a\n- b",
            "<ul>\n<li>\n<pre><code>a\n\n</code></pre>\n</li>\n<li>b</li>\n</ul>",
        ),
        (
            "1. a\n   ```js\n   b\n2. c\n3. d",
            "<ol>\n<li>a\n<pre><code class=\"language-js\">b\n</code></pre>\n</li>\n<li>c</li>\n<li>d</li>\n</ol>",
        ),
        (
            "- ```js\n  a\n1. b",
            "<ul>\n<li>\n<pre><code class=\"language-js\">a\n\n</code></pre>\n</li>\n</ul>\n<ol>\n<li>b</li>\n</ol>",
        ),
        (
            "1. a\n   - ```\n2. b",
            "<ol>\n<li>a\n<ul>\n<li>\n<pre><code></code></pre>\n</li>\n</ul>\n</li>\n<li>b</li>\n</ol>",
        ),
        (
            "- a\n  ```\n  - b\n\n- c\n\nd",
            "<ul>\n<li>a\n<pre><code>- b\n</code></pre>\n</li>\n<li>c</li>\n</ul>\n<p>d</p>",
        ),
        (
            "- a\n  > ```\n1. b",
            "<ul>\n<li>a\n<blockquote>\n<pre><code></code></pre>\n</blockquote>\n</li>\n</ul>\n<ol>\n<li>b</li>\n</ol>",
        ),
        (
            "[^1]: ```\n1. ~~~\n- a\n\nb[^1]",
            "<ol>\n<li>\n<pre><code></code></pre>\n</li>\n</ol>\n<ul>\n<li>a</li>\n</ul>\n<p>b<sup><a href=\"#user-content-fn-1\" id=\"user-content-fnref-1\" data-footnote-ref=\"\" aria-describedby=\"footnote-label\">1</a></sup></p>\n<section data-footnotes=\"\" class=\"footnotes\"><h2 id=\"footnote-label\" class=\"sr-only\">Footnotes</h2>\n<ol>\n<li id=\"user-content-fn-1\">\n<pre><code></code></pre>\n<a href=\"#user-content-fnref-1\" data-footnote-backref=\"\" aria-label=\"Back to reference 1\" class=\"data-footnote-backref\">↩</a>\n</li>\n</ol>\n</section>",
        ),
        (
            "- a\n  > ```\n\n1. b",
            "<ul>\n<li>a\n<blockquote>\n<pre><code></code></pre>\n</blockquote>\n</li>\n</ul>\n<ol>\n<li>b</li>\n</ol>",
        ),
        (
            "-\ta\n  > ```\n1. b",
            "<ul>\n<li>a</li>\n</ul>\n<blockquote>\n<pre><code></code></pre>\n</blockquote>\n<ol>\n<li>b</li>\n</ol>",
        ),
        (
            "1. a\n<br>\n- ```\n2. b",
            "<ol>\n<li>a\n&lt;br&gt;</li>\n</ol>\n<ul>\n<li>\n<pre><code></code></pre>\n</li>\n</ul>\n<ol start=\"2\">\n<li>b</li>\n</ol>",
        ),
        (
            "- > ```\n\n  ```\n1. b",
            "<ul>\n<li>\n<blockquote>\n<pre><code></code></pre>\n</blockquote>\n<pre><code></code></pre>\n</li>\n</ul>\n<ol>\n<li>b</li>\n</ol>",
        ),
        (
            "1. - ```\n\t```\n    c\n- d",
            "<ol>\n<li>\n<ul>\n<li>\n<pre><code></code></pre>\n</li>\n</ul>\n<pre><code>c\n\n</code></pre>\n</li>\n</ol>\n<ul>\n<li>d</li>\n</ul>",
        ),
    ]);
}

/// A tag on a line of its own right behind the text of a list, a quote or a note is part of it.
#[test]
fn a_tag_behind_a_list_is_part_of_it() {
    assert_html(&[
        (
            "- a\n<br>\n\nb",
            "<ul>\n<li>a\n&lt;br&gt;</li>\n</ul>\n<p>b</p>",
        ),
        (
            "- a\n<br />\n  b\n- c",
            "<ul>\n<li>a\n&lt;br /&gt;b</li>\n<li>c</li>\n</ul>",
        ),
        (
            "1. a\n   - b\n   <hr>\n2. c\n<br>\nd",
            "<ol>\n<li>a\n<ul>\n<li>b</li>\n</ul>\n&lt;hr&gt;\n</li>\n<li>c\n&lt;br&gt;</li>\n</ol>\n<p>d</p>",
        ),
        (
            "> - a\n<br>\n> b",
            "<blockquote>\n<ul>\n<li>a\n&lt;br&gt;</li>\n</ul>\n<p>b</p>\n</blockquote>",
        ),
        (
            "- > a\n<br>\n\nb",
            "<ul>\n<li>\n<blockquote>\n<p>a</p>\n&lt;br&gt;\n</blockquote>\n</li>\n</ul>\n<p>b</p>",
        ),
        (
            "[^1]: a\n<br>\n\nb[^1]",
            "<p>b<sup><a href=\"#user-content-fn-1\" id=\"user-content-fnref-1\" data-footnote-ref=\"\" aria-describedby=\"footnote-label\">1</a></sup></p>\n<section data-footnotes=\"\" class=\"footnotes\"><h2 id=\"footnote-label\" class=\"sr-only\">Footnotes</h2>\n<ol>\n<li id=\"user-content-fn-1\">\n<p>a</p>\n&lt;br&gt;\n<a href=\"#user-content-fnref-1\" data-footnote-backref=\"\" aria-label=\"Back to reference 1\" class=\"data-footnote-backref\">↩</a>\n</li>\n</ol>\n</section>",
        ),
        ("- a\n\n<br>\nb", "<ul>\n<li>a</li>\n</ul>\n&lt;br&gt;\nb"),
        ("- a\n<br>", "<ul>\n<li>a</li>\n</ul>\n&lt;br&gt;"),
        (
            "a\n> <br>\nb",
            "<p>a</p>\n<blockquote>\n&lt;br&gt;\n</blockquote>\n<p>b</p>",
        ),
        (
            "a\n-  <br>\n- b",
            "<p>a</p>\n<ul>\n<li>\n&lt;br&gt;\n</li>\n<li>b</li>\n</ul>",
        ),
        ("[a]: /b\n<br>\nc", "<p>&lt;br&gt;\nc</p>"),
        (
            "a\n>  <br>\n</b>\n",
            "<p>a</p>\n<blockquote>\n &lt;br&gt;\n</blockquote>\n&lt;/b&gt;\n",
        ),
        (
            "1. a\n<br>\n```\n\n-\tb\n",
            "<ol>\n<li>a\n&lt;br&gt;</li>\n</ol>\n<pre><code>\n-\tb\n</code></pre>\n",
        ),
        (
            "-\ta\n   - b\n  <br>\n",
            "<ul>\n<li>a</li>\n<li>b\n  &lt;br&gt;</li>\n</ul>\n",
        ),
        (
            "1.  a\n<br>\n\n    - b\n10. c\n",
            "<ol>\n<li>\n<p>a</p>\n&lt;br&gt;\n<ul>\n<li>b</li>\n</ul>\n</li>\n<li>\n<p>c</p>\n</li>\n</ol>\n",
        ),
    ]);
}

/// The last line end of a text belongs to open code in a list, and to nothing in a quote.
#[test]
fn open_code_in_a_quote_leaves_the_last_line_end() {
    assert_html(&[
        (
            "> ```\n",
            "<blockquote>\n<pre><code></code></pre>\n</blockquote>\n",
        ),
        (
            "- > ```\n  > a\n  >\n",
            "<ul>\n<li>\n<blockquote>\n<pre><code>a\n\n</code></pre>\n</blockquote>\n</li>\n</ul>\n",
        ),
        (
            "> - ```\r\n>   a\r\n",
            "<blockquote>\r\n<ul>\r\n<li>\r\n<pre><code>a\r\n</code></pre>\r\n</li>\r\n</ul>\r\n</blockquote>\r\n",
        ),
        (
            "> ```\n> a\n\nb",
            "<blockquote>\n<pre><code>a\n</code></pre>\n</blockquote>\n<p>b</p>",
        ),
        (
            "- > a\n  ```\n",
            "<ul>\n<li>\n<blockquote>\n<p>a</p>\n</blockquote>\n<pre><code></code></pre>\n</li>\n</ul>",
        ),
    ]);
}

/// Dashes below a heading or a definition are a line across the page.
#[test]
fn dashes_below_a_heading_are_a_line() {
    assert_html(&[
        ("a\n===\n---\nb", "<h1>a</h1>\n<hr />\n<p>b</p>"),
        ("[a]: /a\n---", "<hr />"),
        ("a\n===\n---\nb\n---", "<h1>a</h1>\n<hr />\n<h2>b</h2>"),
        ("[a]: /b\n---\nc\n===\n", "<hr />\n<h1>c</h1>\n"),
    ]);
}

/// A line that looks like the one under a heading is text right below a heading or a definition.
#[test]
fn text_that_looks_like_an_underline_starts_a_heading() {
    assert_html(&[
        ("a\n---\n===\nb\n---", "<h2>a</h2>\n<h2>===\nb</h2>"),
        ("[a]: /b\n-\nc\n---\nd", "<h2>-\nc</h2>\n<p>d</p>"),
        (
            "> a\n> ===\n> --\n> b\n> ---",
            "<blockquote>\n<h1>a</h1>\n<h2>--\nb</h2>\n</blockquote>",
        ),
    ]);
}

/// An emoji next to a mark counts as a sign.
#[test]
fn emojis_do_not_change_what_stands_next_to_them() {
    assert_html(&[
        ("**Tip:**👉 go", "<p>**Tip:**👉 go</p>"),
        ("👉**Go**", "<p>👉<strong>Go</strong></p>"),
        ("**🚀 Fast**ly", "<p><strong>🚀 Fast</strong>ly</p>"),
    ]);
}

/// An address without a mark around it becomes a link.
#[test]
fn addresses_are_links_everywhere() {
    assert_html(&[
        (
            ">www.a.test",
            "<blockquote>\n<p><a href=\"http://www.a.test\">www.a.test</a></p>\n</blockquote>",
        ),
        (
            "(see https://a.test/b_(c)) or d@e.test.",
            r#"<p>(see <a href="https://a.test/b_(c)">https://a.test/b_(c)</a>) or <a href="mailto:d@e.test">d@e.test</a>.</p>"#,
        ),
    ]);
}

/// The marks the text gets while it is read do not move the place of the mini-tool.
#[test]
fn a_tool_stands_right_behind_the_opening_paragraph() {
    for opening in [
        "## #1 a\n\nb",
        "| a |\n|---|\n*b* | 1\n\nc \u{1f642}",
        "## #1 \u{1f680}\n\n\u{1f642}\u{e9} b",
    ] {
        let markdown = format!("{opening}\n-\tc\n  - d\n");
        let offset = tool_offset(&markdown, &Work::new());
        assert_eq!(offset, Some(opening.len()), "{markdown:?}");
    }
}

/// A text of many levels is read like any other.
#[test]
fn deep_levels_are_no_trouble() {
    let markdown = format!("{} a", ">".repeat(100));
    let html = article_html(&markdown, &HtmlOptions::default()).unwrap();
    assert_eq!(html.matches("<blockquote>").count(), 100);
    assert_eq!(html.matches("</blockquote>").count(), 100);
}
