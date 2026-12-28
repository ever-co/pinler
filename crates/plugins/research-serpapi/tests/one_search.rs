// SPDX-License-Identifier: Apache-2.0
//! A search is paid for when it arrives, so it is sent once, however its answer is lost.
#![expect(
    clippy::expect_used,
    reason = "the helpers of a test stop it where it fails"
)]

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, CallError, Failure};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_research_serpapi::{KEY_FIELD, ResearchSerpApi};
use ever_pinler_research_provider_api::testing::conformance::Case;
use ever_pinler_research_provider_api::{ResearchProvider, RunRequest, RunResult};
use ever_pinler_supplier_evidence::testing::provider_with;
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};
use tokio::time::sleep;

const ID: &str = "0123456789abcdef01234567";
const LINE: Reason = Reason::ConnectionClosed;

/// What the supplier does with one request.
enum Reply {
    /// No answer comes.
    Lost,
    /// The headers and a part of the body, and then nothing more.
    Cut,
    /// A whole answer.
    Whole(u16, Value),
    /// A whole answer after these seconds.
    Late(u64, Value),
}

struct Body {
    pieces: VecDeque<Result<Vec<u8>, OutboundError>>,
}

#[async_trait]
impl BodyReader for Body {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        self.pieces.pop_front().transpose()
    }
}

#[derive(Default)]
struct Supplier {
    /// The name of the search in the header of every answer.
    named: &'static str,
    replies: Mutex<VecDeque<Reply>>,
    sent: Mutex<Vec<String>>,
}

#[async_trait]
impl Outbound for Supplier {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let path = request.url.path().to_owned();
        self.sent.lock().expect("the requests").push(path);
        let reply = self.replies.lock().expect("the replies").pop_front();
        let broken = || OutboundError::new(LINE, "the connection was closed");
        let whole = |body: Value| vec![Ok(body.to_string().into_bytes())];
        let (status, pieces) = match reply.expect("a reply for every request") {
            Reply::Lost => return Err(broken()),
            Reply::Cut => (200, vec![Ok(b"{\"search_meta".to_vec()), Err(broken())]),
            Reply::Whole(status, body) => (status, whole(body)),
            Reply::Late(seconds, body) => {
                sleep(Duration::from_secs(seconds)).await;
                (200, whole(body))
            }
        };
        Ok(HttpStream {
            status,
            url: request.url,
            headers: vec![("serpapi-search-id".to_owned(), self.named.to_owned())],
            body: Box::new(Body {
                pieces: pieces.into(),
            }),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// What a run ends with, and the paths it asked for.
async fn ran(
    operation: &str,
    input: Value,
    replies: Vec<Reply>,
) -> (Answer<RunResult>, Vec<String>) {
    let request = Case::new("a search", operation, input).request;
    ran_as(ID, request, replies).await
}

/// The same for a whole request, with another name in the header.
async fn ran_as(
    named: &'static str,
    request: RunRequest,
    replies: Vec<Reply>,
) -> (Answer<RunResult>, Vec<String>) {
    let supplier = Arc::new(Supplier {
        named,
        replies: Mutex::new(replies.into()),
        ..Supplier::default()
    });
    let account = BTreeMap::from([(KEY_FIELD.to_owned(), "made-up-key".to_owned())]);
    let outbound = Arc::clone(&supplier);
    let provider = provider_with(&ResearchSerpApi, &account, &Map::new(), outbound);
    let provider: Arc<dyn ResearchProvider> = provider.expect("a provider");
    let [workspace, _] = two_workspaces();
    let answer = provider.run(&call_in(&workspace), request).await;
    let sent = supplier.sent.lock().expect("the requests").clone();
    (answer, sent)
}

fn rank_check() -> RunRequest {
    let keyword = json!({ "keyword": "salon booking" });
    Case::new("a search", "rank", keyword).request
}

fn finished(status: &str) -> Reply {
    let link = "https://example.com/";
    let page = json!({
        "search_metadata": { "id": ID, "status": status },
        "organic_results": [{ "position": 1, "title": "Shop", "link": link }],
    });
    Reply::Whole(200, page)
}

/// The words of a failed rank check, after which nothing else was asked for.
async fn refused(named: &'static str, reply: Reply) -> String {
    let (answer, sent) = ran_as(named, rank_check(), vec![reply]).await;
    assert_eq!(sent, [SEARCH]);
    answer.expect_err("a failure").log
}

fn archived() -> String {
    format!("/searches/{ID}.json")
}

/// A failure that nobody tries again, so nothing is paid for twice.
fn is_final(error: &CallError) -> bool {
    error.kind == Failure::Permanent && error.wait_seconds.is_none() && error.person.is_none()
}

const SEARCH: &str = "/search.json";

#[tokio::test]
async fn a_lost_answer_sends_nothing_again() {
    let keyword = json!({ "keyword": "salon booking" });
    let (answer, sent) = ran("rank", keyword, vec![Reply::Lost]).await;
    assert_eq!(answer.expect_err("a failure").code, "outcome_unknown");
    assert_eq!(sent, [SEARCH]);
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_breaks_off_is_read_from_the_archive() {
    let keyword = json!({ "keyword": "salon booking" });
    let replies = vec![Reply::Cut, finished("Processing"), finished("Success")];
    let (answer, sent) = ran("rank", keyword, replies).await;
    let place = json!(answer.expect("a result").observations[0]);
    assert_eq!(place["details"]["searchSubmissions"], 1);
    assert_eq!(place["details"]["archiveReads"], 2);
    assert_eq!(sent, [SEARCH.to_owned(), archived(), archived()]);
}

#[tokio::test(start_paused = true)]
async fn a_search_that_is_never_finished_ends_after_a_minute() {
    let keyword = json!({ "keyword": "salon booking" });
    let replies = (0..60).map(|_| finished("Processing")).collect();
    let (answer, sent) = ran("rank", keyword, replies).await;
    let error = answer.expect_err("a failure");
    assert!(is_final(&error), "{error:?}");
    assert_eq!(sent.iter().filter(|path| *path == SEARCH).count(), 1);
    assert_eq!(sent.len(), 1 + 30);
}

#[tokio::test(start_paused = true)]
async fn an_archive_out_of_reach_is_asked_again() {
    let keyword = json!({ "keyword": "salon booking" });
    let busy = || Reply::Whole(503, json!({}));
    let replies = vec![
        finished("Queued"),
        busy(),
        Reply::Lost,
        Reply::Whole(500, json!({})),
        finished("Success"),
    ];
    let (answer, sent) = ran("rank", keyword.clone(), replies).await;
    let place = json!(answer.expect("a result").observations[0]);
    assert_eq!(place["details"]["archiveReads"], 4);
    assert_eq!(sent.iter().filter(|path| *path == SEARCH).count(), 1);

    let always_busy = std::iter::once(finished("Queued")).chain((0..60).map(|_| busy()));
    let (answer, sent) = ran("rank", keyword, always_busy.collect()).await;
    let error = answer.expect_err("a failure");
    assert!(is_final(&error), "{error:?}");
    assert_eq!(error.log, "Search archive returned HTTP 503.");
    assert_eq!(sent.len(), 1 + 30);
}

#[tokio::test(start_paused = true)]
async fn a_search_that_took_too_long_for_the_supplier_is_read_from_the_archive() {
    for status in [408, 504] {
        let replies = vec![Reply::Whole(status, json!({})), finished("Success")];
        let keyword = json!({ "keyword": "salon booking" });
        let (answer, sent) = ran("rank", keyword, replies).await;
        assert!(answer.is_ok(), "{answer:?}");
        assert_eq!(sent, [SEARCH.to_owned(), archived()]);
    }
}

#[tokio::test]
async fn a_rank_check_for_no_project_sends_nothing() {
    for wrong in ["", "https://"] {
        let mut request = rank_check();
        wrong.clone_into(&mut request.project.domain);
        let (answer, sent) = ran_as(ID, request, Vec::new()).await;
        assert_eq!(answer.expect_err("a refusal").code, "invalid_project");
        assert!(sent.is_empty(), "{sent:?}");
    }
}

#[tokio::test]
async fn an_overview_whose_text_is_lost_does_not_pay_for_its_first_search_again() {
    let question = json!({ "prompt": "Which salon?", "engine": "google_ai_overview" });
    let replies = vec![Reply::Whole(200, overview_later()), Reply::Lost];
    let (answer, sent) = ran("answers", question, replies).await;
    let error = answer.expect_err("a failure");
    assert!(is_final(&error), "{error:?}");
    assert_eq!(sent, [SEARCH, SEARCH]);
}

#[tokio::test(start_paused = true)]
async fn an_overview_whose_first_search_took_all_the_time_does_not_send_the_second() {
    let question = json!({ "prompt": "Which salon?", "engine": "google_ai_overview" });
    let replies = vec![Reply::Late(290, overview_later())];
    let (answer, sent) = ran("answers", question, replies).await;
    let error = answer.expect_err("a failure");
    assert!(is_final(&error), "{error:?}");
    assert_eq!(error.code, "out_of_time");
    assert_eq!(sent, [SEARCH]);
}

/// The first answer of an overview whose text has to be asked for.
fn overview_later() -> Value {
    json!({
        "search_metadata": { "id": ID, "status": "Success" },
        "ai_overview": { "page_token": "made-up-token" },
    })
}

#[tokio::test]
async fn a_search_without_a_sound_name_is_not_looked_up() {
    let other = "fedcba987654321001234567";
    let conflicting = "Search supplier returned conflicting receipts.";
    assert_eq!(refused(other, finished("Success")).await, conflicting);
    let unnamed = json!({ "search_metadata": { "id": "../account", "status": "Queued" } });
    let unnamed = refused("../account", Reply::Whole(200, unnamed)).await;
    let no_receipt = "The pending search returned no valid archive receipt.";
    assert_eq!(unnamed, no_receipt);
    let unreadable = "Search supplier returned an unreadable response.";
    assert_eq!(refused("", Reply::Cut).await, unreadable);
    let busy = refused("", Reply::Whole(503, json!({}))).await;
    assert_eq!(busy, "Search supplier returned HTTP 503.");
}
