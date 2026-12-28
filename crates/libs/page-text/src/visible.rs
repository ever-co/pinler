// SPDX-License-Identifier: Apache-2.0
//! The text a reader sees on a page.

use ever_pinler_text_rules::length::utf16_units;

use crate::lines::text_lines;
use crate::page::{NodeId, Page};

/// The longest visible text of a page, in UTF-16 units.
pub const VISIBLE_TEXT: usize = 24_000;

const HIDDEN: [&str; 10] = [
    "script", "style", "noscript", "template", "nav", "aside", "form", "button", "svg", "iframe",
];
const SITE_PARTS: [&str; 2] = ["header", "footer"];
const STORIES: [&str; 2] = ["article", "main"];

/// The text a reader sees on a page, block by block: every heading, paragraph, list and table of its body, without the
/// menus and widgets of the site.
///
/// The header and footer of an article stay, those of the site go. Blocks are kept whole, with an empty line between
/// them, up to [`VISIBLE_TEXT`].
pub fn visible_text(html: &str) -> String {
    let page = Page::read(html);
    let text = page.body_text(is_unseen);
    whole_lines(&text_lines(&text), VISIBLE_TEXT)
}

/// The text of a page that is plain text: its lines as [`visible_text`] gives the blocks of a page, up to the same
/// length.
pub fn plain_text(text: &str) -> String {
    whole_lines(&text_lines(text), VISIBLE_TEXT)
}

fn is_unseen(page: &Page, node: NodeId) -> bool {
    if page.is_one_of(node, &HIDDEN) {
        return true;
    }
    page.is_one_of(node, &SITE_PARTS) && !page.is_inside(node, &STORIES)
}

fn whole_lines(lines: &[String], limit: usize) -> String {
    let mut length = 0;
    let kept = lines.iter().take_while(|line| {
        let end = length + utf16_units(line);
        length = end + "\n\n".len();
        end <= limit
    });
    kept.map(String::as_str).collect::<Vec<&str>>().join("\n\n")
}
