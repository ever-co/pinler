// SPDX-License-Identifier: Apache-2.0
//! For the tests of a channel: a chat service in memory, and the deliveries the old channels made.
//!
//! The files stand in `tests/golden/alerts`: `<channel>-messages.json` holds what a channel sent for each event,
//! `<channel>-failures.json` how it took each answer, `<channel>-start.json` which settings it refused. [`messages`],
//! [`attempts`] and [`starts`] read them, and [`Chat`] holds a channel to them. A case this server cannot have is left
//! out by its name, so a new case is never left out unseen.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    reason = "a test stops at a recorded file it cannot read"
)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use ever_pinler_alert_sink_api::testing::conformance::{Arrived, Bench, OtherEnd, event};
use ever_pinler_alert_sink_api::{AlertDelivery, AlertEvent, AlertSink, Receipt};
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer as Answered, Call, Failure, Nothing};
use ever_pinler_core::env::Env;
use ever_pinler_core::id::CallId;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use serde::Deserialize;
use serde_json::{Value, json};

/// The recorded events no alert of this server can be: an id in capitals, which is written small here, a day no calendar
/// has, positions that are no whole number up to 2,147,483,647, and keys nobody declared.
const NOT_OF_THIS_SERVER: [&str; 5] = [
    "accepted: uuid in capitals",
    "accepted: time that no calendar has",
    "accepted: positions of another kind are not read",
    "accepted: the largest positions",
    "accepted: keys the channels do not read",
];

/// The recorded settings that count otherwise here: an address of nothing but spaces is one nobody set.
const SET_OTHERWISE: [&str; 1] = ["web address of spaces"];

/// The recorded reason that ends in half of a letter, which no text of this server can.
const HALF_A_LETTER: &str =
    "refused, a reason cut inside a pair of a letter outside the first plane";

/// How the service answers one request.
#[derive(Debug, Clone)]
pub enum Answer {
    /// With this status, these headers and this body.
    Status(u16, Vec<(String, String)>, String),
    /// Not at all.
    Fails(Reason),
}

impl Answer {
    /// This status and this body.
    #[must_use]
    pub fn of(status: u16, body: &str) -> Self {
        Self::Status(status, Vec::new(), body.to_owned())
    }
}

#[derive(Default)]
struct State {
    asked: Vec<HttpRequest>,
    next: VecDeque<Answer>,
}

/// A chat service in memory. It answers what the test set, in order, and then takes every message.
#[derive(Clone)]
pub struct ChatService {
    state: Arc<Mutex<State>>,
    /// The body of an answer that took the message.
    taken: &'static str,
}

impl ChatService {
    /// A service that says this when it takes a message.
    #[must_use]
    pub fn new(taken: &'static str) -> Self {
        Self {
            state: Arc::default(),
            taken,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Answers the next request that has no answer yet with this one.
    pub fn answers(&self, answer: Answer) {
        self.state().next.push_back(answer);
    }

    /// Every request it got, in their order.
    #[must_use]
    pub fn asked(&self) -> Vec<HttpRequest> {
        self.state().asked.clone()
    }

    /// The bodies of the requests, as text.
    #[must_use]
    pub fn bodies(&self) -> Vec<String> {
        let asked = self.asked().into_iter();
        let body = |request: HttpRequest| String::from_utf8_lossy(&request.body.0).into_owned();
        asked.map(body).collect()
    }
}

struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for ChatService {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let url = request.url.clone();
        let mut state = self.state();
        state.asked.push(request);
        let taken = || Answer::of(200, self.taken);
        match state.next.pop_front().unwrap_or_else(taken) {
            Answer::Fails(reason) => Err(OutboundError::new(reason, format!("{url} is not there"))),
            Answer::Status(status, headers, body) => Ok(HttpStream {
                status,
                url,
                headers,
                body: Box::new(Whole(Some(body.into_bytes()))),
            }),
        }
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

#[derive(Deserialize)]
struct File<I, O> {
    cases: Vec<Case<I, O>>,
}

#[derive(Deserialize)]
struct Case<I, O> {
    name: String,
    input: (I,),
    output: O,
}

fn cases<I, O>(text: &str) -> Vec<Case<I, O>>
where
    I: for<'de> Deserialize<'de>,
    O: for<'de> Deserialize<'de>,
{
    let file: File<I, O> = serde_json::from_str(text).expect("a file of recorded cases");
    file.cases
}

/// An event an old channel got, and what it sent.
#[derive(Debug, Clone)]
pub struct Message {
    /// The name of the case.
    pub name: String,
    /// The settings beside those of the channel.
    pub settings: HashMap<String, String>,
    /// The event.
    pub event: AlertEvent,
    /// What the channel did, in the form of its file.
    pub output: Value,
}

#[derive(Deserialize)]
struct MessageInput {
    settings: HashMap<String, String>,
    event: Value,
}

/// The messages of a file such as `slack-messages.json`.
#[must_use]
pub fn messages(text: &str) -> Vec<Message> {
    let mut found = Vec::new();
    for Case {
        name,
        input: (MessageInput { settings, event },),
        output,
    } in cases::<MessageInput, Value>(text)
    {
        if NOT_OF_THIS_SERVER.contains(&name.as_str()) {
            continue;
        }
        let event = serde_json::from_value(event).expect("an event of an alert");
        found.push(Message {
            name,
            settings,
            event,
            output,
        });
    }
    assert!(!found.is_empty(), "the file holds no message");
    found
}

/// How an old channel took the answers of its service.
#[derive(Debug, Clone)]
pub struct Attempt {
    /// The name of the case.
    pub name: String,
    /// The answers, in their order.
    pub answers: Vec<Answer>,
    /// The sentence of the failure, or None when the alert was delivered.
    pub failure: Option<String>,
    /// The waits between two requests, in milliseconds.
    pub waits: Vec<u64>,
    /// How many requests the channel sent.
    pub requests: usize,
}

#[derive(Deserialize)]
struct AttemptInput {
    answers: Vec<RecordedAnswer>,
    abort: Option<String>,
}

#[derive(Deserialize)]
struct RecordedAnswer {
    status: Option<u16>,
    body: Option<String>,
    json: Option<Value>,
    #[serde(default)]
    headers: HashMap<String, String>,
    #[serde(rename = "abortAfter", default)]
    abort_after: bool,
    fails: Option<Value>,
}

#[derive(Deserialize)]
struct AttemptOutput {
    error: Option<String>,
    requests: Vec<Value>,
    waits: Vec<u64>,
}

/// The attempts of a file such as `slack-failures.json` in which the service answered. A case that stops the delivery or
/// that names an error of the old HTTP client is left out: the deadline and the reasons of this client have tests of
/// their own.
#[must_use]
pub fn attempts(text: &str) -> Vec<Attempt> {
    let mut found = Vec::new();
    for case in cases::<AttemptInput, AttemptOutput>(text) {
        let (AttemptInput { answers, abort },) = case.input;
        let is_stopped = abort.is_some() || answers.iter().any(|answer| answer.abort_after);
        let has_no_answer = answers.iter().any(|answer| answer.fails.is_some());
        if is_stopped || has_no_answer || case.name == HALF_A_LETTER {
            continue;
        }
        found.push(Attempt {
            name: case.name,
            answers: answers.into_iter().map(answer).collect(),
            failure: case.output.error,
            waits: case.output.waits,
            requests: case.output.requests.len(),
        });
    }
    assert!(!found.is_empty(), "the file holds no attempt");
    found
}

/// Settings an old channel was started with.
#[derive(Debug, Clone)]
pub struct Start {
    /// The name of the case.
    pub name: String,
    /// All its settings.
    pub settings: HashMap<String, String>,
    /// The sentence that stopped the start, or None when it started.
    pub refused: Option<String>,
}

#[derive(Deserialize)]
struct StartOutput {
    start: Option<String>,
}

/// The starts of a file such as `slack-start.json`.
#[must_use]
pub fn starts(text: &str) -> Vec<Start> {
    let recorded = cases::<HashMap<String, String>, StartOutput>(text).into_iter();
    let here = recorded.filter(|case| !SET_OTHERWISE.contains(&case.name.as_str()));
    let found: Vec<Start> = here
        .map(|case| Start {
            name: case.name,
            settings: case.input.0,
            refused: case.output.start,
        })
        .collect();
    assert!(!found.is_empty(), "the file holds no start");
    found
}

fn answer(recorded: RecordedAnswer) -> Answer {
    let json = recorded.json.map(|json| json.to_string());
    let body = recorded.body.or(json).unwrap_or_default();
    let headers = recorded.headers.into_iter().collect();
    Answer::Status(recorded.status.unwrap_or(200), headers, body)
}

/// A channel of a chat service on its bench: the plugin with its settings, before [`ChatService`].
pub struct Chat<'a> {
    plugin: &'a dyn Plugin,
    settings: HashMap<String, String>,
    service: ChatService,
    sink: Arc<dyn AlertSink>,
}

impl<'a> Chat<'a> {
    /// The channel of this plugin with these settings, on the clock of [`TEST_NOW`], before a service that says `taken`
    /// when it takes a message.
    #[must_use]
    pub fn new(
        plugin: &'a dyn Plugin,
        settings: HashMap<String, String>,
        taken: &'static str,
    ) -> Self {
        let service = ChatService::new(taken);
        let sink = channel(plugin, &settings, &service);
        Self {
            plugin,
            settings,
            service,
            sink,
        }
    }

    /// The same channel with more settings, before a new service.
    #[must_use]
    pub fn with(&self, more: &HashMap<String, String>) -> Self {
        let mut settings = self.settings.clone();
        settings.extend(more.clone());
        Self::new(self.plugin, settings, self.service.taken)
    }

    /// The channel.
    #[must_use]
    pub fn sink(&self) -> &dyn AlertSink {
        &*self.sink
    }

    /// The service behind it.
    #[must_use]
    pub fn service(&self) -> &ChatService {
        &self.service
    }

    /// Delivers this event, for a caller that waits this long.
    pub async fn deliver(&self, event: AlertEvent, wait: time::Duration) -> Answered<Receipt> {
        let delivery = AlertDelivery::of(&event).expect("an event as its bytes");
        let call = Call::new(CallId(CountedIds::nth(0xA1EB)), TEST_NOW + wait);
        self.sink.deliver(&call, delivery).await
    }

    /// Every recorded message goes out again as the same request.
    pub async fn sends_what_was_recorded(&self, text: &str) {
        for message in messages(text) {
            let Message {
                name,
                settings,
                event,
                output,
            } = message;
            let chat = self.with(&settings);
            let taken = chat.deliver(event, time::Duration::MINUTE).await;
            assert_eq!(taken, Ok(Receipt::default()), "{name}");
            let sent: Vec<Value> = chat.service.asked().iter().map(as_recorded).collect();
            let mut recorded = output["requests"].as_array().cloned().unwrap_or_default();
            recorded.iter_mut().for_each(with_read_body);
            assert_eq!(sent, recorded, "{name}");
        }
    }

    /// Every recorded answer ends as it did: the same waits, the same number of requests, the same sentence. The test
    /// stops the clock of its runtime, so a wait takes no time, and hands in how much of it has passed.
    pub async fn takes_answers_as_recorded(&self, text: &str, passed: impl Fn() -> Duration) {
        for attempt in attempts(text) {
            let name = &attempt.name;
            let chat = self.with(&HashMap::new());
            for answer in attempt.answers {
                chat.service.answers(answer);
            }
            let before = passed();
            let event = event(1, "rank-changed");
            let taken = chat.deliver(event, time::Duration::MINUTE).await;
            let waited = Duration::from_millis(attempt.waits.iter().sum());
            assert_eq!(passed().checked_sub(before), Some(waited), "{name}");
            assert_eq!(chat.service.asked().len(), attempt.requests, "{name}");
            let failure = taken.err().map(|error| error.log);
            assert_eq!(failure, attempt.failure, "{name}");
        }
    }

    /// Every recorded start is refused with the same sentence, or goes through. Refused settings send nothing.
    pub async fn starts_as_recorded(&self, text: &str) {
        let call = Call::new(CallId(CountedIds::nth(0xA1EC)), TEST_NOW);
        for Start {
            name,
            settings,
            refused,
        } in starts(text)
        {
            let chat = Self::new(self.plugin, settings, self.service.taken);
            let checked = chat.sink.check_settings(&call, Nothing {}).await;
            let said = checked.err().and_then(|error| error.person);
            assert_eq!(said, refused, "{name}");
            let event = event(1, "run-failed");
            let taken = chat.deliver(event, time::Duration::MINUTE).await;
            let halted = taken.err().map(|error| (error.kind, error.person));
            let expected = refused.map(|sentence| (Failure::Halt, Some(sentence)));
            assert_eq!(halted, expected, "{name}");
            let sent = usize::from(halted.is_none());
            assert_eq!(chat.service.asked().len(), sent, "{name}");
        }
    }

    /// Whatever goes wrong, no error holds one of these secrets.
    pub async fn tells_no_secret(&self, secrets: &[&str]) {
        let reasons = [
            Reason::NameNotFound,
            Reason::ConnectionRefused,
            Reason::TimedOut,
            Reason::HostNotGranted,
            Reason::Other,
        ];
        let answers = [301, 400, 401, 404, 429, 500].map(|status| {
            let body = format!("nothing is at {}", secrets.join(" "));
            Answer::of(status, &body)
        });
        for answer in reasons.map(Answer::Fails).into_iter().chain(answers) {
            let chat = self.with(&HashMap::new());
            chat.service.answers(answer.clone());
            let event = event(1, "run-failed");
            let taken = chat.deliver(event, time::Duration::MINUTE).await;
            let told = format!("{:?}", taken.expect_err("the service did not take it"));
            for secret in secrets {
                assert!(!told.contains(secret), "{answer:?}: {told}");
            }
        }
    }
}

/// A request in the form of the recordings, with its body read.
fn as_recorded(request: &HttpRequest) -> Value {
    let headers: HashMap<&str, &str> = request
        .headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    let body: Value = serde_json::from_slice(&request.body.0).expect("a body of JSON");
    json!({
        "url": request.url.as_str(),
        "method": request.method,
        "headers": headers,
        "body": body,
        "signal": "the signal of the delivery",
    })
}

fn with_read_body(recorded: &mut Value) {
    let body = recorded["body"].as_str().unwrap_or_default();
    let body = serde_json::from_str(body).expect("a recorded body of JSON");
    recorded["body"] = body;
}

fn channel(
    plugin: &dyn Plugin,
    settings: &HashMap<String, String>,
    service: &ChatService,
) -> Arc<dyn AlertSink> {
    let manifest = plugin.manifest();
    let env = Env::from_source(settings.clone()).declared(&manifest.env);
    let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
        .env(env.expect("every setting of a channel may be missing"))
        .outbound(Arc::new(service.clone()))
        .build();
    let mut registrar = Registrar::default();
    plugin.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let contract = (registration.factory)(host).expect("the channel is made with any settings");
    contract.get::<dyn AlertSink>().expect("an alert channel")
}

#[async_trait]
impl Bench for Chat<'_> {
    fn sink(&self) -> Arc<dyn AlertSink> {
        Arc::clone(&self.sink)
    }

    fn answer_next(&self, answer: OtherEnd) {
        self.service.answers(match answer {
            OtherEnd::Busy => Answer::of(503, "busy"),
            OtherEnd::Refuse => Answer::of(404, "not_found"),
            OtherEnd::Silent => Answer::Fails(Reason::TimedOut),
        });
    }

    async fn arrived(&self) -> Vec<Arrived> {
        let bodies = self.service.bodies().into_iter();
        let arrived = bodies.map(|text| Arrived {
            key: text.clone(),
            text,
        });
        arrived.collect()
    }
}
