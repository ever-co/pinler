// SPDX-License-Identifier: Apache-2.0
//! What the Markdown of an article holds: its words, its links, its headings and its figures.

use ever_pinler_article_output::youtube_video_id;
use ever_pinler_host_rules::belongs_to_site;
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::words::words;
use url::Url;

use super::patterns::{
    AUTOMATIC_LINK, BARE_ADDRESS, BETWEEN_PARAGRAPHS, FIGURE, INLINE_HANDLER, MARKDOWN_LINK,
    SCHEME, SECTION_HEADING, TOP_HEADING, UNSAFE_TAG,
};

const SAFE_SCHEMES: [&str; 3] = ["http", "https", "mailto"];

/// The targets of the links: those with a text first, then the bare ones.
pub(super) fn links(markdown: &str) -> Vec<&str> {
    let mut links = MARKDOWN_LINK.groups(markdown);
    links.extend(AUTOMATIC_LINK.groups(markdown));
    links
}

/// The words of the text, with the text of a link and without its target.
fn read_words(markdown: &str) -> String {
    let only_text = |link: &str| {
        let end = link.find("](").map_or(link.len(), |bracket| bracket + 1);
        link[..end].to_owned()
    };
    words(&MARKDOWN_LINK.rewrite(markdown, only_text))
}

/// How many words a reader reads.
pub(crate) fn word_count(markdown: &str) -> usize {
    read_words(markdown).split_whitespace().count()
}

/// The first words of the text.
pub(super) fn lead(markdown: &str, count: usize) -> String {
    let words = read_words(markdown);
    let lead: Vec<&str> = words.split(' ').take(count).collect();
    lead.join(" ")
}

/// The scheme of a link that is neither a web nor a mail address, as it stands in the link.
pub(super) fn unsafe_scheme(link: &str) -> Option<&str> {
    let scheme = SCHEME.groups(trim(link)).first().copied()?;
    let is_safe = SAFE_SCHEMES.contains(&scheme.to_ascii_lowercase().as_str());
    (!is_safe).then_some(scheme)
}

/// Whether the text brings HTML that runs or frames something.
pub(super) fn embeds_code(markdown: &str) -> bool {
    UNSAFE_TAG.is_in(markdown) || INLINE_HANDLER.is_in(markdown)
}

pub(super) fn has_top_heading(markdown: &str) -> bool {
    TOP_HEADING.is_in(markdown)
}

pub(super) fn has_sections(markdown: &str) -> bool {
    SECTION_HEADING.is_in(markdown)
}

/// How many paragraphs give a figure and no link.
pub(super) fn unsourced_figures(markdown: &str) -> usize {
    let paragraphs = BETWEEN_PARAGRAPHS.split(markdown).into_iter();
    let unsourced = paragraphs.filter(|text| FIGURE.is_in(text) && links(text).is_empty());
    unsourced.count()
}

/// Whether the text links to the site. A relative link stays on it, an absolute one counts when its host is the domain
/// or under it, and a link to a section of the same page counts as none.
pub(super) fn links_to_site(markdown: &str, domain: &str) -> bool {
    let site = domain.to_lowercase();
    let Ok(base) = Url::parse(&format!("https://{site}/")) else {
        return false;
    };
    let leads_there = |link: &str| {
        let address = base.join(link).ok();
        let host = address.as_ref().and_then(Url::host_str);
        host.is_some_and(|host| belongs_to_site(host, &site))
    };
    let links = links(markdown).into_iter();
    links
        .filter(|link| !trim(link).starts_with('#'))
        .any(leads_there)
}

fn without_section(address: &str) -> Option<Url> {
    let mut url = Url::parse(trim(address)).ok()?;
    url.set_fragment(None);
    Some(url)
}

/// Whether the text links to a page, whichever section of it.
pub(super) fn links_to(markdown: &str, page: &str) -> bool {
    let Some(wanted) = without_section(page) else {
        return false;
    };
    let mut links = links(markdown).into_iter();
    links.any(|link| without_section(link).as_ref() == Some(&wanted))
}

/// Whether the text shows a video. A line with only its address shows the player, as a link to it does.
pub(super) fn shows_video(markdown: &str, video: &str) -> bool {
    let Some(wanted) = youtube_video_id(video) else {
        return false;
    };
    let lines = markdown.split('\n').map(trim);
    let alone = lines.filter(|line| BARE_ADDRESS.is_in(line));
    let mut addresses = links(markdown).into_iter().map(trim).chain(alone);
    addresses.any(|address| youtube_video_id(address).as_ref() == Some(&wanted))
}
