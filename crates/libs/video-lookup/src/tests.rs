// SPDX-License-Identifier: Apache-2.0

use ever_pinler_plugin_api::testing::recorded::Recorded;
use serde_json::{Value, json};

use super::*;

const WATCH: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

fn site(answer: &Value) -> Recorded {
    let request = json!({
        "method": "GET", "url": LOOKUP, "query": { "url": WATCH, "format": "json" },
        "headers": { "accept": "application/json" },
    });
    let exchange = json!({ "name": "the lookup", "request": request, "answer": answer });
    Recorded::from_files(&[&json!({ "exchanges": [exchange] }).to_string()])
}

async fn refusal(answer: &Value) -> Refusal {
    let read = read_video(&site(answer), WATCH).await;
    read.expect_err("a refusal")
}

#[tokio::test]
async fn a_pasted_address_gives_the_title_and_the_channel() {
    let answer = json!({ "status": 200, "json": {
        "type": "video", "title": " Reminder texts that work ", "author_name": "Salon Owners Club",
        "author_url": "https://www.youtube.com/@salonowners", "thumbnail_url": "https://tracker.example/pixel.gif",
    } });
    let site = site(&answer);
    let read = read_video(&site, " https://youtu.be/dQw4w9WgXcQ?t=42 ").await;
    let video = Video {
        id: "dQw4w9WgXcQ".to_owned(),
        address: WATCH.to_owned(),
        title: "Reminder texts that work".to_owned(),
        channel: Some("Salon Owners Club".to_owned()),
        channel_url: Some("https://www.youtube.com/@salonowners".to_owned()),
        thumbnail: "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg".to_owned(),
    };
    assert_eq!(read, Ok(video));
    assert_eq!(site.asked().len(), 1);
}

#[tokio::test]
async fn an_address_that_shows_no_video_is_refused_without_a_question() {
    let site = site(&json!({ "status": 200, "json": {} }));
    for address in [
        "https://vimeo.com/123456",
        "https://www.youtube.com/channel/UC1234567890",
        "not an address",
    ] {
        assert_eq!(read_video(&site, address).await, Err(Refusal::NoVideo));
    }
    assert_eq!(site.asked().len(), 0);
    assert!(!Refusal::NoVideo.is_outage());
}

#[tokio::test]
async fn a_private_a_missing_and_an_unreachable_video_each_say_which() {
    let ends = [
        (401, Refusal::Withheld),
        (403, Refusal::Withheld),
        (400, Refusal::Missing),
        (404, Refusal::Missing),
    ];
    for (status, end) in ends {
        let refusal = refusal(&json!({ "status": status, "text": "Not Found" })).await;
        assert_eq!((refusal, refusal.is_outage()), (end, false), "{status}");
    }
    let outage = refusal(&json!({ "status": 503, "text": "" })).await;
    assert_eq!(
        outage.to_string(),
        "YouTube answered HTTP 503. Try again later."
    );
    assert!(outage.is_outage());
    for lost in [
        json!({ "reason": "timed_out" }),
        json!({ "status": 302, "headers": { "location": "https://example.com/" }, "text": "" }),
        json!({ "status": 200, "text": "<html>" }),
    ] {
        let refusal = refusal(&lost).await;
        assert_eq!(refusal, Refusal::NotReached, "{lost}");
        assert!(refusal.is_outage());
    }
}

#[tokio::test]
async fn a_video_without_a_title_is_missing_and_a_long_title_is_cut() {
    for answer in [json!({}), json!([]), json!({ "title": "  " })] {
        let refusal = refusal(&json!({ "status": 200, "json": answer })).await;
        assert_eq!(refusal, Refusal::Missing);
    }
    let long = json!({ "title": "a".repeat(301), "author_name": " ", "author_url": "javascript:alert(1)" });
    let read = read_video(&site(&json!({ "status": 200, "json": long })), WATCH).await;
    let video = read.expect("a video");
    assert_eq!(video.title.len(), LONGEST_TITLE);
    assert_eq!((video.channel, video.channel_url), (None, None));
}
