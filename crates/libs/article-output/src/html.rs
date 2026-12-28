// SPDX-License-Identifier: Apache-2.0
//! The HTML of an article, as the published API, every webhook and every post carry it.

use crate::address::web_address;
use crate::article::Tool;
use crate::markdown::{Paragraph, Rendered, render};
use crate::nofollow::NofollowRule;
use crate::tool::tool_frame;
use crate::video::{Videos, is_video, with_videos};
use crate::work::{TooLongError, Work};

/// How the HTML of an article is written. The default is players for videos, no mini-tool and no marks on links.
#[derive(Debug, Clone, Copy, Default)]
pub struct HtmlOptions<'a> {
    /// How a video stands in it.
    pub videos: Videos,
    /// The mini-tool, shown after the opening paragraph.
    pub tool: Option<&'a Tool>,
    /// Which links are marked `nofollow`. Relative links and links of other schemes never are.
    pub nofollow: Option<&'a NofollowRule>,
}

/// Turns the Markdown of an article into HTML. HTML inside the Markdown is escaped, so an article can only give the
/// markup Markdown itself describes, with the players and the mini-tool Pinler adds.
///
/// # Errors
///
/// [`TooLongError`] when a paragraph, a table or the whole text holds so much that the server would work on it for long.
pub fn article_html(markdown: &str, options: &HtmlOptions<'_>) -> Result<String, TooLongError> {
    let work = Work::new();
    let rendered = render(markdown, &work);
    let html = match options.tool {
        Some(tool) => with_tool(&rendered, options.videos, tool),
        None => with_videos(&rendered.html, options.videos),
    };
    let html = match options.nofollow {
        Some(rule) => with_nofollow(&html, rule),
        None => html,
    };
    work.checked(html, markdown)
}

/// Text for a field that a site shows as HTML, such as the title of a post.
#[must_use]
pub fn escape_html(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// The paragraph the mini-tool follows. One that becomes a player is no opening paragraph.
fn opening_paragraph(rendered: &Rendered) -> Option<&Paragraph> {
    let mut paragraphs = rendered.paragraphs.iter();
    paragraphs.find(|paragraph| !is_video(&rendered.html[paragraph.html.clone()]))
}

/// Where the opening paragraph ends in the Markdown, in bytes. None when the article has no such paragraph.
pub(crate) fn tool_offset(markdown: &str, work: &Work) -> Option<usize> {
    let rendered = render(markdown, work);
    opening_paragraph(&rendered).map(|paragraph| rendered.end_in(markdown, paragraph))
}

fn with_tool(rendered: &Rendered, videos: Videos, tool: &Tool) -> String {
    let html = &rendered.html;
    let opening = match videos {
        Videos::Player => opening_paragraph(rendered),
        // An address stays a paragraph, so the first one counts whatever it holds.
        Videos::Address => rendered.paragraphs.first(),
    };
    let mut place = opening.map_or(0, |paragraph| paragraph.html.end);
    if opening.is_some() && html[place..].starts_with('\n') {
        place += 1;
    }
    let (before, after) = html.split_at(place);
    with_videos(before, videos) + &tool_frame(tool) + &with_videos(after, videos)
}

const LINK: &str = "<a href=\"";

/// Raw HTML is escaped, so every link tag in the HTML is one the Markdown made.
fn with_nofollow(html: &str, rule: &NofollowRule) -> String {
    let mut marked = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(LINK) {
        let start = at + LINK.len();
        let end = rest[start..]
            .find('"')
            .map_or(rest.len(), |length| start + length + 1);
        let (tag, after) = rest.split_at(end);
        marked.push_str(tag);
        let href = tag[start..].trim_end_matches('"');
        if web_address(href).is_some_and(|url| rule.marks(&url)) {
            marked.push_str(" rel=\"nofollow\"");
        }
        rest = after;
    }
    marked.push_str(rest);
    marked
}
