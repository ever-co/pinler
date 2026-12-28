// SPDX-License-Identifier: Apache-2.0
//! The title and the channel of a video, read from the answer YouTube gives every site that wants to show one. It needs
//! no key and costs nothing. It also says whether the owner lets other sites show the video, so it comes before a paid
//! reading of the same video.

use ever_pinler_article_output::{youtube_video_id, youtube_watch_address};
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Outbound};
use ever_pinler_supplier_evidence::values::{object, text};
use ever_pinler_supplier_evidence::{read_value, safe_link};
use ever_pinler_text_rules::characters::trim;
use ever_pinler_text_rules::length::first_units;
use url::Url;

/// The host that is asked. Whoever reads videos needs the right to call it.
pub const HOST: &str = "www.youtube.com";

const LOOKUP: &str = "https://www.youtube.com/oembed";
const TIMEOUT_MS: u64 = 15_000;
const LARGEST_ANSWER: u64 = 1024 * 1024;
/// In UTF-16 units.
const LONGEST_TITLE: usize = 300;

/// A public video.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Video {
    /// Its id.
    pub id: String,
    /// The address of its watch page.
    pub address: String,
    /// Its title.
    pub title: String,
    /// The name of its channel.
    pub channel: Option<String>,
    /// The page of its channel.
    pub channel_url: Option<String>,
    /// The address of its picture.
    pub thumbnail: String,
}

/// Why a video cannot be used, in words for a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// The address leads to no video.
    #[error("Paste the address of a YouTube video, such as https://www.youtube.com/watch?v=...")]
    NoVideo,
    /// The owner keeps it off other sites.
    #[error("The owner of this video does not let other sites show it. Choose another video.")]
    Withheld,
    /// It is private, or there is none.
    #[error("YouTube has no public video at this address. Check it, or choose another video.")]
    Missing,
    /// No answer came, or one that cannot be read.
    #[error("YouTube did not answer. Try again in a minute.")]
    NotReached,
    /// The site failed, with this status.
    #[error("YouTube answered HTTP {0}. Try again later.")]
    Failed(u16),
}

impl Refusal {
    /// Whether the site could not be asked, so nothing is known about the video. Another try may find it.
    #[must_use]
    pub const fn is_outage(self) -> bool {
        matches!(self, Self::NotReached | Self::Failed(_))
    }

    const fn of(status: u16) -> Self {
        match status {
            401 | 403 => Self::Withheld,
            400 | 404 => Self::Missing,
            // The site leads on to another address. The old app called that no answer.
            301 | 302 | 303 | 307 | 308 => Self::NotReached,
            _ => Self::Failed(status),
        }
    }
}

/// The picture of a video. Its address is built from the id, so a page never loads a picture somebody else named.
#[must_use]
pub fn thumbnail(id: &str) -> String {
    format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")
}

/// Reads the video an address of YouTube shows.
///
/// # Errors
///
/// When the address shows no video, when the video may not be shown, and when the site cannot be asked.
pub async fn read_video(http: &dyn Outbound, address: &str) -> Result<Video, Refusal> {
    let id = youtube_video_id(trim(address)).ok_or(Refusal::NoVideo)?;
    let address = youtube_watch_address(&id);
    let answer = http.send(question(&address)?).await;
    let answer = answer.map_err(|_| Refusal::NotReached)?;
    if !answer.is_success() {
        return Err(Refusal::of(answer.status));
    }
    video(id, address, &answer)
}

fn question(address: &str) -> Result<HttpRequest, Refusal> {
    let parameters = [("url", address), ("format", "json")];
    let url = Url::parse_with_params(LOOKUP, parameters).map_err(|_| Refusal::NoVideo)?;
    let limits = CallOptions {
        timeout_ms: TIMEOUT_MS,
        max_bytes: LARGEST_ANSWER,
        ..CallOptions::default()
    };
    let request = HttpRequest::get(url).header("accept", "application/json");
    Ok(request.options(limits))
}

fn video(id: String, address: String, answer: &HttpAnswer) -> Result<Video, Refusal> {
    let answer = read_value("YouTube", &answer.body.0).map_err(|_| Refusal::NotReached)?;
    let answer = object(Some(&answer));
    let title = first_units(trim(text(answer.get("title"))), LONGEST_TITLE);
    if title.is_empty() {
        return Err(Refusal::Missing);
    }
    let channel = trim(text(answer.get("author_name")));
    Ok(Video {
        thumbnail: thumbnail(&id),
        id,
        address,
        title: title.to_owned(),
        channel: (!channel.is_empty()).then(|| channel.to_owned()),
        channel_url: safe_link(answer.get("author_url")).map(String::from),
    })
}

#[cfg(test)]
mod tests;
