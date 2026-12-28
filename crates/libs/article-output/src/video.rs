// SPDX-License-Identifier: Apache-2.0
//! Videos in an article: a paragraph that holds nothing but a link to one becomes its player.

use url::Url;

use crate::address::web_address;

const HOSTS: [&str; 3] = ["www.youtube.com", "youtube.com", "m.youtube.com"];
const SHORT_HOST: &str = "youtu.be";
const ID_LENGTH: usize = 11;
const PLAYER_FEATURES: &str =
    "accelerometer; clipboard-write; encrypted-media; gyroscope; picture-in-picture; web-share";

/// How a video stands in the HTML of an article.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Videos {
    /// As a player.
    #[default]
    Player,
    /// As its plain address in a paragraph, for a site that embeds addresses itself.
    Address,
}

/// The id of the video an address of YouTube shows: a watch page, a short link, a Short, a live page or an embed
/// address.
#[must_use]
pub fn youtube_video_id(address: &str) -> Option<String> {
    let url = web_address(address)?;
    let host = url.host_str()?;
    let id = if host == SHORT_HOST {
        url.path().strip_prefix('/').map(str::to_owned)
    } else if HOSTS.contains(&host) {
        id_on_site(&url)
    } else {
        None
    };
    id.filter(|id| is_id(id))
}

/// The address of the watch page of a video.
#[must_use]
pub fn youtube_watch_address(id: &str) -> String {
    format!("https://www.youtube.com/watch?v={id}")
}

fn id_on_site(url: &Url) -> Option<String> {
    if url.path() == "/watch" {
        let mut pairs = url.query_pairs();
        return pairs
            .find(|(name, _)| name == "v")
            .map(|(_, id)| id.into_owned());
    }
    let mut parts = url.path().split('/').skip(1);
    let kind = parts.next()?;
    if !matches!(kind, "shorts" | "embed" | "live") {
        return None;
    }
    parts.next().map(str::to_owned)
}

fn is_id(id: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    id.len() == ID_LENGTH && id.bytes().all(allowed)
}

/// Whether the HTML of a paragraph is nothing but a link to a video.
pub(crate) fn is_video(paragraph: &str) -> bool {
    only_link(paragraph).is_some_and(|(link, rest)| rest.is_empty() && link.video_id().is_some())
}

/// Puts the players, or the plain addresses, in the place of the paragraphs that hold nothing but a link to a video.
pub(crate) fn with_videos(html: &str, form: Videos) -> String {
    let mut written = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(at) = rest.find(LINK_PARAGRAPH) {
        let (before, from) = rest.split_at(at);
        written.push_str(before);
        let found = only_link(from).and_then(|(link, after)| Some((link.shown(form)?, after)));
        if let Some((shown, after)) = found {
            written.push_str(&shown);
            rest = after;
        } else {
            written.push_str(LINK_PARAGRAPH);
            rest = &from[LINK_PARAGRAPH.len()..];
        }
    }
    written.push_str(rest);
    written
}

const LINK_PARAGRAPH: &str = "<p><a href=\"";

/// A paragraph that holds nothing but a link without markup in its text. Both parts are HTML.
struct OnlyLink<'a> {
    href: &'a str,
    text: &'a str,
}

/// Reads such a paragraph at the start of the HTML, and what follows it.
fn only_link(html: &str) -> Option<(OnlyLink<'_>, &str)> {
    let (href, after) = html.strip_prefix(LINK_PARAGRAPH)?.split_once('"')?;
    let (text, end) = after.strip_prefix('>')?.split_once('<')?;
    let rest = end.strip_prefix("/a></p>")?;
    Some((OnlyLink { href, text }, rest))
}

impl OnlyLink<'_> {
    fn video_id(&self) -> Option<String> {
        youtube_video_id(&self.href.replace("&amp;", "&"))
    }

    fn shown(&self, form: Videos) -> Option<String> {
        let id = self.video_id()?;
        Some(match form {
            Videos::Player => self.player(&id),
            Videos::Address => format!("<p>{}</p>", youtube_watch_address(&id)),
        })
    }

    /// The text of the link is HTML already, so it can stand as the title of the player.
    fn player(&self, id: &str) -> String {
        let bare = self.text == self.href;
        let title = if bare { "Video" } else { self.text };
        format!(
            "<figure class=\"pinler-video\"><iframe src=\"https://www.youtube-nocookie.com/embed/{id}\" \
             title=\"{title}\" width=\"560\" height=\"315\" loading=\"lazy\" allow=\"{PLAYER_FEATURES}\" \
             referrerpolicy=\"strict-origin-when-cross-origin\" allowfullscreen></iframe></figure>"
        )
    }
}
