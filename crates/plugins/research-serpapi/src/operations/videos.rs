// SPDX-License-Identifier: Apache-2.0
//! The videos of YouTube for a search phrase.

use ever_pinler_article_output::{youtube_video_id, youtube_watch_address};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_research_provider_api::{Observation, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{number, object, rows, text};
use ever_pinler_supplier_evidence::{Details, InputCheck, is_blank, observation, safe_link};
use ever_pinler_video_lookup::thumbnail;
use serde_json::{Map, Value};

use super::sources::{self, Phrase, QUERY, country_field, filled, is_complete, phrase_field};
use crate::search::{Deadline, submit};

pub(super) const KEY: &str = "videos";

pub(super) fn offer() -> Offer {
    let what = "Find YouTube videos for a search phrase, with their channel, length and thumbnail.";
    Offer::new(KEY, what)
        .fields(vec![phrase_field(), country_field()])
        .metering(Metering::PerRun)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    if !is_blank(request.input.get(QUERY)) {
        read(request)?;
    }
    Ok(Plan::PER_RUN)
}

fn read(request: &RunRequest) -> Answer<Phrase> {
    Phrase::read(InputCheck::new(&request.input), request)
}

pub(super) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let phrase = read(request)?;
    let found = submit(
        host,
        &phrase.parameters("youtube", "search_query"),
        Deadline::from_now(),
    )
    .await?;
    if !is_complete(&found) {
        let log = "The search supplier could not complete the video search. Check the connection and allowance.";
        return Err(CallError::permanent("search_failed", log));
    }
    let videos = rows(found.data.get("video_results")).filter_map(video);
    Ok(phrase.result("video-search", sources::receipt(&found), videos))
}

/// A video, or nothing for a row that leads to none or has no title.
fn video(row: &Map<String, Value>) -> Option<Observation> {
    let id = youtube_video_id(text(row.get("link")))?;
    let title = filled(row.get("title"))?;
    let channel = object(row.get("channel"));
    let length = text(row.get("length"));
    let details = Details::new()
        .with("videoId", id.as_str())
        .with("channel", filled(channel.get("name")))
        .with(
            "channelUrl",
            safe_link(channel.get("link")).map(String::from),
        )
        .with("length", is_length(length).then_some(length))
        .with("published", filled(row.get("published_date")))
        .with("views", number(row.get("views")))
        .with("thumbnail", thumbnail(&id));
    Some(Observation {
        url: Some(youtube_watch_address(&id)),
        ..observation("video", title, details)
    })
}

/// `1:23` or `1:02:03`: one or two digits, and then one or two parts of two digits.
fn is_length(text: &str) -> bool {
    let mut parts = text.split(':');
    let has_digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let first = parts.next().unwrap_or_default();
    let others: Vec<&str> = parts.collect();
    (1..=2).contains(&first.len())
        && has_digits(first)
        && (1..=2).contains(&others.len())
        && others
            .iter()
            .all(|part| part.len() == 2 && has_digits(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_written_in_minutes_or_in_hours() {
        for length in ["1:23", "12:04", "1:02:03", "10:00:59"] {
            assert!(is_length(length), "{length}");
        }
        for other in [
            "",
            "soon",
            "123",
            ":23",
            "123:04",
            "1:2",
            "1:02:03:04",
            "1:23 ",
            "a:23",
        ] {
            assert!(!is_length(other), "{other}");
        }
    }
}
