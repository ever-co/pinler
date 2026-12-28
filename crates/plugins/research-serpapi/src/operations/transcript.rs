// SPDX-License-Identifier: Apache-2.0
//! What a video says, read from its captions.
//!
//! The video is looked up first, which costs nothing. So a video that is private, or that its owner keeps off other
//! sites, is refused before the search that is paid for.

use std::cmp::Ordering;

use ever_pinler_article_output::{youtube_video_id, youtube_watch_address};
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Metering, Offer};
use ever_pinler_plugin_api::settings::Field;
use ever_pinler_research_provider_api::{Observation, Observed, Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::values::{is_set, rows, text};
use ever_pinler_supplier_evidence::{InputCheck, is_blank, observation};
use ever_pinler_text_rules::characters::{is_space, trim};
use ever_pinler_text_rules::length::first_units;
use ever_pinler_text_rules::loose;
use ever_pinler_video_lookup::{Refusal, read_video};
use serde_json::{Map, Value};

use super::sources::{self, has_succeeded};
use crate::search::{Deadline, Parameters, submit};

pub(super) const KEY: &str = "transcript";

const VIDEO: &str = "video";
const LANGUAGE: &str = "Caption language code (defaults to the project language)";
/// The most of a video that is kept, in UTF-16 units.
const LONGEST_TEXT: usize = 15_000;

pub(super) fn offer() -> Offer {
    let what = "Read what a YouTube video says from its captions, with its title and channel.";
    Offer::new(KEY, what)
        .fields(vec![
            Field::text(VIDEO, "YouTube video address").required(),
            Field::text("language", LANGUAGE).says_optional(),
        ])
        .metering(Metering::PerRun)
}

pub(super) fn plan(request: &RunRequest) -> Answer<Plan> {
    if !is_blank(request.input.get(VIDEO)) {
        Reading::read(request)?;
    }
    Ok(Plan::PER_RUN)
}

pub(super) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let reading = Reading::read(request)?;
    let address = youtube_watch_address(&reading.video);
    let video = read_video(host.http()?.as_ref(), &address).await;
    let video = video.map_err(not_shown)?;
    let found = submit(host, &reading.parameters(), Deadline::from_now()).await?;
    let failed = |log: &str| Err(CallError::permanent("search_failed", log));
    if is_set(found.data.get("error")) {
        return failed(
            "The search supplier found no captions for this video. Choose a video with captions.",
        );
    }
    if !has_succeeded(&found) {
        return failed(
            "The search supplier could not read this video. Check the connection and allowance.",
        );
    }
    let said = Said::read(&found.data);
    if said.text.is_empty() {
        return failed("This video has no captions Pinler can read. Choose a video with captions.");
    }
    let details = sources::receipt(&found)
        .with("videoId", video.id)
        .with("channel", video.channel)
        .with("channelUrl", video.channel_url)
        .with("language", reading.language)
        .with("text", said.text.as_str())
        .with("truncated", said.is_cut);
    let read = Observation {
        value: Some(Observed::Number(words(&said.text).count().into())),
        url: Some(video.address),
        ..observation("video-transcript", video.title, details)
    };
    Ok(RunResult {
        observations: vec![read],
        ..RunResult::default()
    })
}

/// Nothing is paid for yet, so a site that cannot be asked now may be asked again.
fn not_shown(refusal: Refusal) -> CallError {
    let log = refusal.to_string();
    if refusal.is_outage() {
        return CallError::retry("video_site_not_reached", log);
    }
    CallError::permanent("video_not_shown", log)
}

struct Reading {
    /// The id of the video.
    video: String,
    language: String,
}

impl Reading {
    fn read(request: &RunRequest) -> Answer<Self> {
        let mut check = InputCheck::new(&request.input);
        let video = youtube_video_id(trim(text(check.value(VIDEO))));
        if video.is_none() {
            check.refuse(Refusal::NoVideo.to_string());
        }
        let language = match check.value("language") {
            None | Some(Value::Null) => Some(request.project.language.as_str()),
            Some(Value::String(chosen)) if chosen.is_empty() => {
                Some(request.project.language.as_str())
            }
            Some(chosen) => chosen.as_str(),
        };
        let language = language.map(trim).filter(|language| is_language(language));
        if language.is_none() {
            check.refuse(format!("{LANGUAGE}: enter a code such as en or pt-BR."));
        }
        check.end()?;
        Ok(Self {
            video: video.unwrap_or_default(),
            language: language.unwrap_or_default().to_owned(),
        })
    }

    fn parameters(&self) -> Parameters {
        vec![
            ("engine", "youtube_video_transcript".to_owned()),
            ("v", self.video.clone()),
            ("language_code", self.language.clone()),
        ]
    }
}

/// `en`, `pt-BR` or `zh-Hans-CN`.
fn is_language(text: &str) -> bool {
    let mut parts = text.split('-');
    let first = parts.next().unwrap_or_default();
    let is_first =
        (2..=3).contains(&first.len()) && first.bytes().all(|byte| byte.is_ascii_alphabetic());
    is_first
        && parts.all(|part| {
            (2..=8).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphanumeric())
        })
}

/// The words of a video.
struct Said {
    /// One block for each chapter, opened by its title.
    text: String,
    is_cut: bool,
}

struct Chapter {
    title: String,
    start: f64,
}

/// What is said in one chapter, or before the first one.
#[derive(Default)]
struct Part {
    heading: Option<String>,
    snippets: Vec<String>,
}

impl Part {
    fn block(&self) -> Option<String> {
        if self.snippets.is_empty() {
            return None;
        }
        let said = self.snippets.join(" ");
        Some(match &self.heading {
            Some(heading) => format!("{heading}\n{said}"),
            None => said,
        })
    }
}

impl Said {
    fn read(data: &Map<String, Value>) -> Self {
        let mut chapters = chapters(data).into_iter().peekable();
        let mut parts = Vec::new();
        let mut part = Part::default();
        for row in rows(data.get("transcript")) {
            let snippet = one_line(text(row.get("snippet")));
            if snippet.is_empty() {
                continue;
            }
            let start = start_of(row);
            while let Some(chapter) = chapters.next_if(|chapter| chapter.start <= start) {
                let next = Part {
                    heading: Some(chapter.title),
                    ..Part::default()
                };
                parts.push(std::mem::replace(&mut part, next));
            }
            part.snippets.push(snippet);
        }
        parts.push(part);
        let blocks: Vec<String> = parts.iter().filter_map(Part::block).collect();
        Self::cut(blocks.join("\n\n"))
    }

    /// Ends a long text with its last whole word, so nobody reads half a one.
    fn cut(text: String) -> Self {
        let kept = first_units(&text, LONGEST_TEXT);
        if kept.len() == text.len() {
            return Self {
                text,
                is_cut: false,
            };
        }
        let end = kept.rfind(' ').filter(|end| *end > 0);
        Self {
            text: kept[..end.unwrap_or(kept.len())].to_owned(),
            is_cut: true,
        }
    }
}

/// The chapters with a title, in the order of the video.
fn chapters(data: &Map<String, Value>) -> Vec<Chapter> {
    let chapters = rows(data.get("chapters")).map(|row| Chapter {
        title: one_line(text(row.get("chapter"))),
        start: start_of(row),
    });
    let mut chapters: Vec<Chapter> = chapters
        .filter(|chapter| !chapter.title.is_empty())
        .collect();
    chapters.sort_by(|one, other| {
        let order = one.start.partial_cmp(&other.start);
        order.unwrap_or(Ordering::Equal)
    });
    chapters
}

/// When a row begins, in thousandths of a second. The supplier writes a number or its text.
fn start_of(row: &Map<String, Value>) -> f64 {
    let written = row.get("start_ms").map(loose::text);
    let start = written.and_then(|written| loose::number(&written));
    start.filter(|start| start.is_finite()).unwrap_or(0.0)
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_space).filter(|word| !word.is_empty())
}

fn one_line(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn said(data: &Value) -> Said {
        Said::read(data.as_object().expect("an object"))
    }

    #[test]
    fn a_long_text_ends_with_a_whole_word() {
        let words = (0..4_000).map(|at| json!({ "start_ms": at, "snippet": format!("word{at}") }));
        let said = said(&json!({ "transcript": words.collect::<Vec<_>>() }));
        assert!(said.text.ends_with(" word1788 word1789"));
        assert_eq!((said.text.len(), said.is_cut), (14_999, true));
    }

    #[test]
    fn a_text_of_one_word_is_cut_where_the_room_ends() {
        let word = "a".repeat(LONGEST_TEXT + 1);
        let said = said(&json!({ "transcript": [{ "snippet": word }] }));
        assert_eq!((said.text.len(), said.is_cut), (LONGEST_TEXT, true));
    }

    #[test]
    fn a_chapter_opens_the_words_that_begin_with_it_or_later() {
        let said = said(&json!({
            "transcript": [
                { "snippet": "Before." }, { "start_ms": "60000", "snippet": "Of the second." },
            ],
            "chapters": [
                { "chapter": "Second", "start_ms": "60000" }, { "chapter": "First", "start_ms": 100 },
                { "chapter": " ", "start_ms": 0 },
            ],
        }));
        assert_eq!(said.text, "Before.\n\nSecond\nOf the second.");
        assert!(!said.is_cut);
    }

    #[test]
    fn a_language_is_a_code_with_its_parts() {
        for code in ["en", "pt-BR", "zh-Hans-CN", "es-419", "gsw"] {
            assert!(is_language(code), "{code}");
        }
        for other in [
            "",
            "e",
            "engl",
            "en-",
            "en_GB",
            "en-a",
            "en-abcdefghi",
            "e1",
            "日本",
        ] {
            assert!(!is_language(other), "{other}");
        }
    }
}
