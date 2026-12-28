// SPDX-License-Identifier: Apache-2.0
//! Brave Answers sends its answer as a stream of pieces. The sources and the cost stand between tags inside the text,
//! so the text is put together first and the tags are cut out of the whole.

use std::collections::BTreeSet;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Reason};
use ever_pinler_supplier_evidence::values::{is_set, number, object, rows, text};
use ever_pinler_supplier_evidence::{
    Citation, TIMEOUT_MS, failed, limits, project_locale, read_value,
};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Number, Value, json};

use super::{KeyHeader, Question, Read, named, request, source};

pub(crate) const HOST: &str = "api.search.brave.com";
const ADDRESS: &str = "https://api.search.brave.com/res/v1/chat/completions";
const SERVICE: &str = "Brave Answers";
const MODEL: &str = "brave";
/// The longest stream that is read.
const MOST_BYTES: u64 = 2_000_000;

pub(crate) async fn ask(host: &HostHandle, question: &Question<'_>) -> Answer<Read> {
    let project = question.project;
    let body = json!({
        "model": MODEL,
        "messages": [{ "role": "user", "content": question.prompt }],
        "stream": true,
        "country": project.market,
        "language": project.language,
        "enable_citations": true,
    });
    let request = request(host, ADDRESS, &KeyHeader::Bearer, &body)?;
    let stream = Stream::read(&received(host, request.options(options())).await?)?;
    let tagged = Tagged::read(&stream.text);
    Ok(Read {
        answer: tagged.text,
        citations: (!tagged.citations.is_empty()).then_some(tagged.citations),
        model: stream.model,
        requested_model: Some(MODEL.to_owned()),
        locale: project_locale(Some(&project.market), Some(&project.language)),
        cost: tagged.cost,
        ..Read::default()
    })
}

fn options() -> CallOptions {
    CallOptions {
        max_bytes: MOST_BYTES,
        ..limits(TIMEOUT_MS)
    }
}

async fn received(host: &HostHandle, request: HttpRequest) -> Answer<String> {
    let answer = host.http()?.send(request).await.map_err(|error| {
        if error.reason == Reason::TooLarge {
            let log = "Answer exceeds the collection limit.";
            return CallError::permanent("answer_too_large", log);
        }
        error.into()
    })?;
    if !answer.is_success() {
        let log = format!("Brave Answers returned HTTP {}.", answer.status);
        return Err(failed(answer.status, answer.header("retry-after"), log));
    }
    Ok(answer.text().into_owned())
}

/// A stream that came to its proper end.
#[derive(Debug, PartialEq, Eq)]
struct Stream {
    text: String,
    /// The model, when every piece that names one names the same.
    model: Option<String>,
}

impl Stream {
    fn read(received: &str) -> Answer<Self> {
        let mut text_of_all = String::new();
        let mut models = BTreeSet::new();
        let mut is_finished = false;
        let received = received.trim_start_matches('\u{feff}');
        let pieces = received
            .lines()
            .filter_map(|line| line.strip_prefix("data:"));
        for piece in pieces.map(trim).filter(|piece| !piece.is_empty()) {
            if piece == "[DONE]" {
                is_finished = true;
                continue;
            }
            let piece = read_value(SERVICE, piece.as_bytes())?;
            let piece = object(Some(&piece));
            if is_set(piece.get("error")) {
                let log = "The answer stream reported a failure.";
                return Err(CallError::permanent("stream_failed", log));
            }
            models.extend(named(piece.get("model")));
            for choice in rows(piece.get("choices")) {
                text_of_all.push_str(text(object(choice.get("delta")).get("content")));
                is_finished |= text(choice.get("finish_reason")) == "stop";
            }
        }
        if !is_finished {
            let log = "The answer stream ended before completion.";
            return Err(CallError::permanent("stream_cut", log));
        }
        let is_one = models.len() == 1;
        Ok(Self {
            text: text_of_all,
            model: models.pop_first().filter(|_| is_one),
        })
    }
}

/// A text without the tags of the service, and what stood in them.
#[derive(Debug, Default, PartialEq, Eq)]
struct Tagged {
    text: String,
    citations: Vec<Citation>,
    cost: Option<Number>,
}

/// What stands between two tags, as `<usage>{…}</usage>`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    Citation,
    Usage,
}

impl Tag {
    const ALL: [Self; 2] = [Self::Citation, Self::Usage];

    const fn marks(self) -> (&'static str, &'static str) {
        match self {
            Self::Citation => ("<citation>", "</citation>"),
            Self::Usage => ("<usage>", "</usage>"),
        }
    }
}

impl Tagged {
    fn read(whole: &str) -> Self {
        let mut read = Self::default();
        let mut rest = whole;
        // A tag that no later one closes is text. It is looked for once, however many of them open.
        let mut open: Vec<Tag> = Tag::ALL.to_vec();
        while let Some(start) = rest.find('<') {
            let (before, behind) = rest.split_at(start);
            read.text.push_str(before);
            let tag = open.iter().find(|tag| behind.starts_with(tag.marks().0));
            let Some(tag) = tag.copied() else {
                read.text.push('<');
                rest = behind.get(1..).unwrap_or_default();
                continue;
            };
            let (opening, closing) = tag.marks();
            let inside = behind.get(opening.len()..).unwrap_or_default();
            if let Some((payload, after)) = inside.split_once(closing) {
                read.take(tag, payload);
                rest = after;
            } else {
                open.retain(|one| *one != tag);
                rest = behind;
            }
        }
        read.text.push_str(rest);
        read
    }

    /// A source that cannot be read still counts as one, so nobody takes the list for a whole one. The last cost counts.
    fn take(&mut self, tag: Tag, payload: &str) {
        let said: Option<Value> = serde_json::from_str(payload).ok();
        match (tag, said) {
            (Tag::Citation, Some(said)) => self.citations.push(source(&said)),
            (Tag::Citation, None) => self.citations.push(Citation::default()),
            (Tag::Usage, Some(said)) => {
                self.cost = number(object(Some(&said)).get("X-Request-Total-Cost"));
            }
            (Tag::Usage, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(content: &str) -> String {
        let piece = json!({ "model": "one", "choices": [{ "delta": { "content": content } }] });
        format!("data: {piece}\n\n")
    }

    fn ended(received: &str) -> String {
        Stream::read(received).expect_err("a failure").log
    }

    #[test]
    fn a_stream_is_whole_with_a_reason_to_stop_or_with_its_last_line() {
        let stop = r#"data:{"model":" one ","choices":[{"finish_reason":"stop"}]}"#;
        for end in ["data: [DONE]\n", stop] {
            let received = format!(
                "\u{feff}: a comment\r\n{}{}{end}",
                piece("Two "),
                piece("days.")
            );
            let expected = Stream {
                text: "Two days.".to_owned(),
                model: Some("one".to_owned()),
            };
            assert_eq!(Stream::read(&received).expect("an answer"), expected);
        }
        let cut = "The answer stream ended before completion.";
        assert_eq!(ended(&piece("Two ")), cut);
        assert_eq!(ended(""), cut);
        let full = r#"data:{"choices":[{"delta":{"content":"a"},"finish_reason":"length"}]}"#;
        assert_eq!(ended(full), cut);
    }

    #[test]
    fn a_piece_that_cannot_be_read_ends_the_stream_without_its_words() {
        let error = ended("data: made-up-key\n\ndata: [DONE]\n");
        assert_eq!(error, "Brave Answers returned no JSON: line 1, column 1");
        let reported = format!("{}data: {{\"error\":\"made-up-key\"}}\n", piece("a"));
        assert_eq!(ended(&reported), "The answer stream reported a failure.");
    }

    #[test]
    fn a_tag_without_an_end_is_text() {
        for text in [
            "2 < 3",
            "<usage>{}",
            "<usage></citation>",
            "<citation",
            "<b>a</b>",
            "<",
        ] {
            let expected = Tagged {
                text: text.to_owned(),
                ..Tagged::default()
            };
            assert_eq!(Tagged::read(text), expected);
        }
    }

    #[test]
    fn the_first_end_closes_a_tag_and_the_last_cost_counts() {
        let whole = concat!(
            "a<usage>{\"X-Request-Total-Cost\":1}</usage>b<usage>no JSON</usage>",
            "<citation>{\"url\":\"https://example.com/\",\"title\":7}</citation></citation>",
            "<usage>{\"X-Request-Total-Cost\":0.0042}</usage><citation>[]</citation>c",
        );
        let read = Tagged::read(whole);
        assert_eq!(read.text, "ab</citation>c");
        assert_eq!(read.cost, Number::from_f64(0.0042));
        let sources = [Citation::of("https://example.com/"), Citation::default()];
        assert_eq!(read.citations, sources);
        let without = format!("{whole}<usage>{{}}</usage>");
        assert_eq!(Tagged::read(&without).cost, None);
    }

    #[test]
    fn many_open_tags_are_read_in_one_go() {
        let whole = "<usage>".repeat(200_000);
        let start = std::time::Instant::now();
        assert_eq!(Tagged::read(&whole).text, whole);
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }
}
