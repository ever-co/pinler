// SPDX-License-Identifier: Apache-2.0
//! The parts every conformance kit is written with: both forms of a contract, recorded exchanges, published schemas.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

pub mod support;

use std::path::Path;
use std::sync::Arc;

use ever_pinler_core::contract::{Answer, Call, CallError, Failure, Pieces};
use ever_pinler_core::id::CallId;
use ever_pinler_core::{async_trait, contract};
use ever_pinler_plugin_api::outbound::{
    AllowedHost, CallOptions, HttpRequest, Method, Outbound, Reason, Redirects,
};
use ever_pinler_plugin_api::testing::forms::{Form, both_forms};
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_plugin_api::testing::schemas::{published, published_file};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use support::compare_published;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

/// A question.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Question {
    /// What is asked.
    pub text: String,
}

/// An answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Reply {
    /// What was said.
    pub text: String,
    /// How many words it has.
    pub words: u32,
}

contract! {
    /// Answers questions, a word at a time when asked to.
    pub trait Oracle = "example.oracle" @ 1, Contribution {
        /// Answers at once. A repeat does no harm.
        fn ask(Question) -> Reply as "ask", resend Safe;
        /// Answers a word at a time, which costs money.
        fn tell(Question) -> Reply as "tell", resend Never, pieces String;
    }
}

/// Repeats the question, and refuses an empty one.
struct Echo;

fn reply(question: &Question) -> Answer<Reply> {
    if question.text.is_empty() {
        let refused = CallError::permanent("empty", "an empty question");
        return Err(refused.person("Ask something."));
    }
    let words = question.text.split(' ').count();
    let words = u32::try_from(words).expect("a few words");
    Ok(Reply {
        text: question.text.clone(),
        words,
    })
}

#[async_trait]
impl Oracle for Echo {
    async fn ask(&self, _: &Call, input: Question) -> Answer<Reply> {
        reply(&input)
    }

    async fn tell(
        &self,
        _: &Call,
        input: Question,
        pieces: &mut dyn Pieces<String>,
    ) -> Answer<Reply> {
        for word in input.text.split(' ') {
            pieces.piece(word.to_owned()).await?;
        }
        reply(&input)
    }
}

/// Its answers are lost on the way back.
struct Lost;

#[async_trait]
impl Oracle for Lost {
    async fn ask(&self, _: &Call, _: Question) -> Answer<Reply> {
        Err(CallError::answer_lost("no answer in time"))
    }

    async fn tell(&self, _: &Call, _: Question, _: &mut dyn Pieces<String>) -> Answer<Reply> {
        Err(CallError::answer_lost("no answer in time"))
    }
}

fn call() -> Call {
    Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH)
}

fn question(text: &str) -> Question {
    Question {
        text: text.to_owned(),
    }
}

/// A small kit, as a contract crate writes one.
async fn kit(oracle: &dyn Oracle, form: Form) {
    let asked = oracle.ask(&call(), question("open on sundays")).await;
    assert_eq!(asked.expect("a reply").words, 3, "{form:?}");
    let mut words: Vec<String> = Vec::new();
    let told = oracle
        .tell(&call(), question("open on sundays"), &mut words)
        .await;
    assert_eq!(told.expect("a reply").text, "open on sundays", "{form:?}");
    assert_eq!(words, ["open", "on", "sundays"], "{form:?}");
    let refused = oracle.ask(&call(), question("")).await.expect_err("empty");
    assert_eq!(refused.kind, Failure::Permanent, "{form:?}");
    assert_eq!(
        refused.person.as_deref(),
        Some("Ask something."),
        "{form:?}"
    );
}

#[tokio::test]
async fn a_sample_contract_passes_its_kit_in_both_forms() {
    let forms = both_forms::<dyn Oracle>(Arc::new(Echo));
    assert_eq!(
        forms.each_ref().map(|(form, _)| *form),
        [Form::InProcess, Form::Json]
    );
    for (form, oracle) in forms {
        kit(&*oracle, form).await;
    }
}

#[tokio::test]
async fn a_lost_answer_of_a_paid_call_is_never_worth_another_try_in_either_form() {
    for (form, oracle) in both_forms::<dyn Oracle>(Arc::new(Lost)) {
        let safe = oracle.ask(&call(), question("a")).await.expect_err("lost");
        assert_eq!(
            (safe.kind, &*safe.code),
            (Failure::Retry, "answer_lost"),
            "{form:?}"
        );
        let paid = oracle
            .tell(&call(), question("a"), &mut Vec::<String>::new())
            .await;
        let paid = paid.expect_err("lost");
        let settled = (paid.kind, &*paid.code);
        assert_eq!(settled, (Failure::Permanent, "outcome_unknown"), "{form:?}");
    }
}

#[test]
fn a_contract_publishes_its_messages_with_the_envelope() {
    let document: Value = serde_json::from_str(&published::<dyn Oracle>()).expect("JSON");
    assert_eq!(document["contract"], "example.oracle@1");
    assert_eq!(document["seam"], "contribution");
    let operations = document["operations"].as_array().expect("operations");
    assert_eq!(operations[1]["name"], "tell");
    assert_eq!(operations[1]["resend"], "never");
    assert_eq!(operations[1]["pieces"], true);
    assert_eq!(operations[1]["piece"]["type"], "string");
    assert_eq!(operations[0].get("piece"), None);
    assert_eq!(operations[0]["input"]["required"], json!(["text"]));
    let envelope = &document["envelope"];
    assert_eq!(envelope["additionalProperties"], false);
    let members = envelope["properties"].as_object().expect("members");
    let names: Vec<&str> = members.keys().map(String::as_str).collect();
    assert!(!names.contains(&"credentials"), "{names:?}");
    let file = published_file::<dyn Oracle>("crates/contracts/oracle");
    assert!(
        file.ends_with("contracts/extensions/example.oracle@1.json"),
        "{file:?}"
    );
}

#[test]
fn a_published_schema_is_written_when_missing_and_compared_without_line_endings() {
    let folder =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("published-{}", std::process::id()));
    let file = folder.join("extensions").join("example.oracle@1.json");
    let written = published::<dyn Oracle>();
    let missing = compare_published(&file, &written).expect_err("missing");
    assert!(
        missing.ends_with("was missing and is written now: commit it"),
        "{missing}"
    );
    assert_eq!(std::fs::read_to_string(&file).expect("written"), written);
    assert_eq!(compare_published(&file, &written), Ok(()));
    std::fs::write(&file, written.replace('\n', "\r\n")).expect("converted");
    assert_eq!(compare_published(&file, &written), Ok(()));
    let grown = published::<dyn grown::Oracle>();
    let changed = compare_published(&file, &grown).expect_err("changed");
    assert!(
        changed.starts_with("the messages of this contract changed"),
        "{changed}"
    );
}

/// The same contract with one more member in an answer.
pub mod grown {
    use super::{Question, contract};
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};

    /// An answer with its language.
    #[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
    pub struct Reply {
        /// What was said.
        pub text: String,
        /// How many words it has.
        pub words: u32,
        /// Its language.
        pub language: String,
    }

    contract! {
        /// Answers questions, a word at a time when asked to.
        pub trait Oracle = "example.oracle" @ 1, Contribution {
            /// Answers at once. A repeat does no harm.
            fn ask(Question) -> Reply as "ask", resend Safe;
            /// Answers a word at a time, which costs money.
            fn tell(Question) -> Reply as "tell", resend Never, pieces String;
        }
    }
}

#[test]
fn a_changed_message_changes_the_published_schema() {
    let before = published::<dyn Oracle>();
    let after = published::<dyn grown::Oracle>();
    assert_ne!(before, after);
    assert!(after.contains("\"language\""));
}

const EXCHANGES: &str = r#"{
  "about": "A made-up supplier.",
  "exchanges": [
    {
      "name": "search by keyword",
      "request": { "method": "GET", "url": "https://api.example.com/v1/search", "query": { "q": "pins" }, "headers": { "authorization": "Bearer made-up" } },
      "answer": { "json": { "results": [1, 2] } }
    },
    {
      "name": "the first submission",
      "request": { "method": "POST", "url": "https://api.example.com/v1/tasks", "body": { "keyword": "pins" } },
      "answer": { "status": 201, "json": { "id": "t-1" } },
      "times": 1
    },
    {
      "name": "the task is read later",
      "request": { "url": "https://api.example.com/v1/tasks/*" },
      "answer": { "json": { "id": "t-1", "done": true } },
      "after": "the first submission"
    },
    {
      "name": "a page that moved",
      "request": { "url": "https://www.example.com/old" },
      "answer": { "status": 301, "headers": { "Location": "/new" } }
    },
    {
      "name": "a page that moves on and on",
      "request": { "url": "https://www.example.com/loop" },
      "answer": { "status": 302, "headers": { "location": "/loop" } }
    },
    {
      "name": "the page it moved to",
      "request": { "url": "https://www.example.com/new" },
      "answer": { "text": "<p>Here.</p>" }
    },
    {
      "name": "a text that mentions a word",
      "request": { "method": "POST", "url": "/v1/messages", "bodyIncludes": ["opening hours"] },
      "answer": { "text": "event: done" }
    }
  ],
  "dns": { "example.com": ["pinler-site-verification=made-up"] }
}"#;

fn get(address: &str) -> HttpRequest {
    HttpRequest::get(Url::parse(address).expect("an address"))
}

#[tokio::test]
async fn a_request_gets_the_first_recorded_answer_that_fits() {
    let recorded = Recorded::from_files(&[EXCHANGES]).refuse_unfitted();
    let search = get("https://api.example.com/v1/search?q=pins&page=1")
        .header("Authorization", "Bearer made-up");
    let answer = recorded.send(search).await.expect("an answer");
    assert_eq!(answer.status, 200);
    assert_eq!(answer.header("content-type"), Some("application/json"));
    assert_eq!(answer.text(), r#"{"results":[1,2]}"#);
    let without_key = recorded
        .send(get("https://api.example.com/v1/search?q=pins"))
        .await;
    assert_eq!(
        without_key.expect_err("no exchange").reason,
        Reason::ConnectionRefused
    );
    assert_eq!(
        recorded.unanswered(),
        ["GET https://api.example.com/v1/search?q=pins"]
    );

    let url = Url::parse("https://other.example.com/v1/messages").expect("an address");
    let text =
        HttpRequest::new(Method::Post, url).json(&json!({ "text": "opening hours of the shop" }));
    let answer = recorded.send(text).await.expect("an answer");
    assert_eq!(
        answer.header("content-type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(answer.text(), "event: done");
}

#[tokio::test]
async fn a_request_no_exchange_fits_stops_the_test_with_the_exchanges_it_knows() {
    let recorded = Arc::new(Recorded::from_files(&[EXCHANGES]));
    let asking = Arc::clone(&recorded);
    let stopped = tokio::spawn(async move {
        let wrong = get("https://api.example.com/v1/serch?q=pins");
        asking.send(wrong).await.map(|answer| answer.status)
    });
    let stopped = stopped.await.expect_err("the test stops").into_panic();
    let said = stopped.downcast_ref::<String>().expect("a sentence");
    assert!(
        said.contains("no recorded exchange fits GET https://api.example.com/v1/serch?q=pins"),
        "{said}"
    );
    assert!(
        said.contains("\"search by keyword\", \"the first submission\""),
        "{said}"
    );
    assert_eq!(recorded.unanswered().len(), 1);
}

#[tokio::test]
async fn a_number_fits_the_same_number_written_another_way() {
    let file = json!({
        "exchanges": [{
            "name": "a cold answer",
            "request": { "method": "POST", "url": "https://api.example.com/v1/chat", "body": { "temperature": 0, "top": 1.0 } },
            "answer": { "json": { "text": "Hello." } }
        }]
    });
    let text = file.to_string();
    let recorded = Recorded::from_files(&[text.as_str()]).refuse_unfitted();
    let url = Url::parse("https://api.example.com/v1/chat").expect("an address");
    for body in [
        json!({ "temperature": 0.0, "top": 1 }),
        json!({ "temperature": 0, "top": 1.0 }),
    ] {
        let asked = HttpRequest::new(Method::Post, url.clone()).json(&body);
        assert_eq!(
            recorded.send(asked).await.expect("fits").status,
            200,
            "{body}"
        );
    }
    let warmer = HttpRequest::new(Method::Post, url).json(&json!({ "temperature": 0.5, "top": 1 }));
    assert!(recorded.send(warmer).await.is_err());
}

#[tokio::test]
async fn an_exchange_answers_so_often_and_after_another() {
    let recorded = Recorded::from_files(&[EXCHANGES]).refuse_unfitted();
    let read = || recorded.send(get("https://api.example.com/v1/tasks/t-1"));
    assert!(read().await.is_err(), "not before the submission");
    let url = Url::parse("https://api.example.com/v1/tasks").expect("an address");
    let submit = || {
        HttpRequest::new(Method::Post, url.clone()).json(&json!({ "keyword": "pins", "depth": 10 }))
    };
    assert_eq!(recorded.send(submit()).await.expect("created").status, 201);
    assert!(recorded.send(submit()).await.is_err(), "once only");
    assert_eq!(recorded.served("the first submission"), 1);
    let task: Value =
        serde_json::from_slice(&read().await.expect("the task").body.0).expect("JSON");
    assert_eq!(task, json!({ "id": "t-1", "done": true }));
    assert_eq!(recorded.asked().len(), 4);
}

fn every_reason() -> [Reason; 19] {
    [
        Reason::NameNotFound,
        Reason::NameNotResolved,
        Reason::ConnectionRefused,
        Reason::ConnectionTimedOut,
        Reason::ConnectionClosed,
        Reason::TimedOut,
        Reason::CertificateExpired,
        Reason::CertificateForAnotherName,
        Reason::CertificateNotVerified,
        Reason::CertificateSelfSigned,
        Reason::AddressNotPublic,
        Reason::PortNotAllowed,
        Reason::SchemeNotAllowed,
        Reason::HostNotGranted,
        Reason::TooLarge,
        Reason::RedirectRefused,
        Reason::TooManyRedirects,
        Reason::RequestNotValid,
        Reason::Other,
    ]
}

#[tokio::test]
async fn every_reason_of_a_failed_call_comes_from_a_file() {
    for reason in every_reason() {
        let name = serde_json::to_value(reason).expect("a name");
        let file = json!({
            "exchanges": [{ "name": "fails", "request": { "url": "https://www.example.com/" }, "answer": { "reason": name } }]
        });
        let text = file.to_string();
        let recorded = Recorded::from_files(&[text.as_str()]);
        let failed = recorded.send(get("https://www.example.com/")).await;
        assert_eq!(failed.expect_err("a failure").reason, reason);
    }
}

#[tokio::test]
async fn the_limits_of_a_call_hold_as_in_the_guarded_client() {
    let recorded = Recorded::from_files(&[EXCHANGES]).in_pieces(3);
    let small = CallOptions {
        max_bytes: 5,
        ..CallOptions::default()
    };
    let page = get("https://www.example.com/new").options(small);
    let too_long = recorded.send(page).await.expect_err("12 bytes");
    assert_eq!(too_long.reason, Reason::TooLarge);
    let whole = recorded.send(get("https://www.example.com/new")).await;
    assert_eq!(whole.expect("in pieces").text(), "<p>Here.</p>");

    let moved = |redirects| {
        let options = CallOptions {
            redirects,
            ..CallOptions::default()
        };
        get("https://www.example.com/old").options(options)
    };
    let returned = recorded
        .send(moved(Redirects::Return))
        .await
        .expect("the move");
    assert_eq!(returned.status, 301);
    let refused = recorded
        .send(moved(Redirects::Refuse))
        .await
        .expect_err("moved");
    assert_eq!(refused.reason, Reason::RedirectRefused);
    let followed = recorded
        .send(moved(Redirects::Follow(1)))
        .await
        .expect("the new page");
    assert_eq!(followed.url.as_str(), "https://www.example.com/new");
    let options = CallOptions {
        redirects: Redirects::Follow(4),
        ..CallOptions::default()
    };
    let looping = recorded
        .send(get("https://www.example.com/loop").options(options))
        .await;
    assert_eq!(
        looping.expect_err("a loop").reason,
        Reason::TooManyRedirects
    );
}

const REDIRECTS: &str = r#"{
  "about": "Answers that lead to another address.",
  "exchanges": [
    {
      "name": "a page that moved to another server",
      "request": { "url": "https://www.example.com/away" },
      "answer": { "status": 302, "headers": { "location": "https://cdn.example.net/new" } }
    },
    {
      "name": "the page on the other server",
      "request": { "url": "https://cdn.example.net/new" },
      "answer": { "text": "<p>There.</p>" }
    },
    {
      "name": "a submission that moved for a moment",
      "request": { "method": "POST", "url": "https://api.example.com/v1/old-tasks" },
      "answer": { "status": 307, "headers": { "location": "/v1/tasks" } }
    },
    {
      "name": "the submission where it moved",
      "request": { "method": "POST", "url": "https://api.example.com/v1/tasks", "body": { "keyword": "pins" } },
      "answer": { "status": 201, "json": { "id": "t-2" } }
    },
    {
      "name": "a page with choices",
      "request": { "url": "https://www.example.com/choices" },
      "answer": { "status": 300, "headers": { "location": "/new" } }
    },
    {
      "name": "a move without an address",
      "request": { "url": "https://www.example.com/nowhere" },
      "answer": { "status": 302 }
    },
    {
      "name": "a page that did not change",
      "request": { "url": "https://www.example.com/same" },
      "answer": { "status": 304, "headers": { "location": "/new" } }
    },
    {
      "name": "the page it moved to",
      "request": { "url": "https://www.example.com/new" },
      "answer": { "text": "<p>Here.</p>" }
    }
  ]
}"#;

fn following(request: HttpRequest) -> HttpRequest {
    let options = CallOptions {
        redirects: Redirects::Follow(4),
        ..CallOptions::default()
    };
    request.options(options)
}

#[tokio::test]
async fn a_key_stays_behind_when_the_answer_leads_to_another_server() {
    let recorded = Recorded::from_files(&[REDIRECTS]);
    let page = get("https://www.example.com/away")
        .header("Authorization", "Bearer made-up")
        .header("Accept", "text/html");
    let answer = recorded.send(following(page)).await.expect("the page");
    assert_eq!(answer.text(), "<p>There.</p>");
    let asked = recorded.asked();
    let names: Vec<&str> = asked[1]
        .headers
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(names, ["Accept"]);
}

#[tokio::test]
async fn a_temporary_redirect_sends_the_same_method_and_body_again() {
    let recorded = Recorded::from_files(&[REDIRECTS]);
    let url = Url::parse("https://api.example.com/v1/old-tasks").expect("an address");
    let submit = HttpRequest::new(Method::Post, url).json(&json!({ "keyword": "pins" }));
    let answer = recorded.send(following(submit)).await.expect("created");
    assert_eq!(answer.status, 201);
    let asked = recorded.asked();
    assert_eq!(asked[1].method, Method::Post);
    assert_eq!(asked[1].body.0, br#"{"keyword":"pins"}"#);
}

#[tokio::test]
async fn an_answer_with_choices_or_without_a_change_is_not_followed() {
    let recorded = Recorded::from_files(&[REDIRECTS]);
    for (address, status) in [
        ("https://www.example.com/choices", 300),
        ("https://www.example.com/same", 304),
    ] {
        let answer = recorded
            .send(following(get(address)))
            .await
            .expect("the answer");
        assert_eq!(answer.status, status);
    }
    assert_eq!(recorded.served("the page it moved to"), 0);
}

#[tokio::test]
async fn a_refused_redirect_fails_even_without_an_address() {
    let recorded = Recorded::from_files(&[REDIRECTS]);
    let options = CallOptions {
        redirects: Redirects::Refuse,
        ..CallOptions::default()
    };
    let page = get("https://www.example.com/nowhere").options(options);
    let refused = recorded.send(page).await.expect_err("a redirect");
    assert_eq!(refused.reason, Reason::RedirectRefused);
    let page = following(get("https://www.example.com/nowhere"));
    assert_eq!(recorded.send(page).await.expect("the answer").status, 302);
}

#[tokio::test]
async fn an_address_with_a_name_and_a_password_is_refused() {
    let recorded = Recorded::from_files(&[REDIRECTS]);
    let page = get("https://made-up:made-up@www.example.com/new");
    let refused = recorded.send(page).await.expect_err("a password");
    assert_eq!(refused.reason, Reason::RequestNotValid);
    assert_eq!(recorded.asked(), Vec::<HttpRequest>::new());
}

#[tokio::test]
async fn a_host_that_was_not_granted_and_a_port_off_the_web_are_refused() {
    let recorded = Recorded::from_files(&[EXCHANGES]);
    let granted = vec![AllowedHost {
        name: "api.example.com".into(),
        below: false,
        by_operator: false,
    }];
    let options = CallOptions {
        allowed_hosts: Some(granted),
        ..CallOptions::default()
    };
    let elsewhere = get("https://www.example.com/new").options(options);
    assert_eq!(
        recorded
            .send(elsewhere)
            .await
            .expect_err("not granted")
            .reason,
        Reason::HostNotGranted
    );
    let options = CallOptions {
        web_ports_only: true,
        ..CallOptions::default()
    };
    let port = get("https://www.example.com:8443/new").options(options);
    assert_eq!(
        recorded.send(port).await.expect_err("a port").reason,
        Reason::PortNotAllowed
    );
    let scheme = recorded.send(get("ftp://www.example.com/new")).await;
    assert_eq!(
        scheme.expect_err("a scheme").reason,
        Reason::SchemeNotAllowed
    );
}

#[tokio::test]
async fn a_lookup_of_text_records_fails_as_the_file_says() {
    let file = json!({
        "dns": {
            "slow.example.com": { "reason": "name_not_resolved" },
            "gone.example.com": { "reason": "name_not_found" },
            "example.com": []
        }
    });
    let text = file.to_string();
    let recorded = Recorded::from_files(&[text.as_str()]);
    let slow = recorded.text_records("slow.example.com").await;
    assert_eq!(slow.expect_err("no answer").reason, Reason::NameNotResolved);
    let gone = recorded.text_records("Gone.example.com").await;
    assert_eq!(gone.expect_err("no name").reason, Reason::NameNotFound);
    let none = recorded.text_records("example.com").await;
    assert_eq!(none.expect("no records"), Vec::<String>::new());
}

#[test]
fn a_name_under_dns_in_another_shape_stops_the_load() {
    for (entry, said) in [
        (json!({ "reason": "timed_out" }), "must be a list of texts"),
        (json!("made-up"), "must be a list of texts"),
        (json!([1]), "lists something that is no text"),
    ] {
        let file = json!({ "dns": { "example.com": entry } }).to_string();
        let stopped = std::panic::catch_unwind(|| Recorded::from_files(&[file.as_str()]));
        let stopped = stopped.expect_err("stopped");
        let message = stopped.downcast_ref::<String>().expect("a sentence");
        assert!(message.contains(said), "{message}");
    }
}

/// The sentence a file stops the load with.
fn stopped_load(file: &Value) -> String {
    let text = file.to_string();
    let stopped = std::panic::catch_unwind(|| Recorded::from_files(&[text.as_str()]));
    let stopped = stopped.expect_err("stopped");
    stopped
        .downcast_ref::<String>()
        .expect("a sentence")
        .clone()
}

#[test]
fn a_part_only_the_stand_in_serves_stops_the_load_with_what_to_write() {
    let exchange = json!({ "name": "a page", "request": { "url": "https://www.example.com/" }, "answer": { "text": "Hi." } });
    for (member, said) in [
        ("codeHost", "write each call as an exchange"),
        ("identity", "write each call as an exchange"),
    ] {
        let mut file = json!({ "exchanges": [exchange.clone()] });
        file[member] = json!({});
        let message = stopped_load(&file);
        assert!(
            message.contains(&format!("the exchange file has \"{member}\"")),
            "{message}"
        );
        assert!(message.contains(said), "{message}");
    }
    for (member, value, said) in [
        ("delayMs", json!(500), "\"reason\": \"timed_out\""),
        ("gate", json!("first"), "with \"after\""),
    ] {
        let mut late = exchange.clone();
        late[member] = value;
        let message = stopped_load(&json!({ "exchanges": [late] }));
        assert!(
            message.contains(&format!("\"a page\" has \"{member}\"")),
            "{message}"
        );
        assert!(message.contains(said), "{message}");
    }
}

#[tokio::test]
async fn text_records_come_from_the_file_and_a_name_without_any_has_none() {
    let recorded = Recorded::from_files(&[EXCHANGES]);
    let found = recorded.text_records("Example.com").await.expect("records");
    assert_eq!(found, ["pinler-site-verification=made-up"]);
    assert_eq!(
        recorded.text_records("example.org").await.expect("none"),
        Vec::<String>::new()
    );
}
