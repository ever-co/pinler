// SPDX-License-Identifier: Apache-2.0
//! For tests: a mail service over HTTP, played in memory, as the bench of the suite of `mail.sender@1`.
//!
//! What every service does the same stands here: it takes a mail and gives it an id, refuses on request, loses an answer,
//! and counts the calls. What is special about one is a [`Service`]: how a mail stands in its requests, which of its
//! answers stands behind which code, and how it proves its reports. The answers themselves come from a file of the plugin,
//! see [`Answers`], so real ones can take their place without a change of the code.
#![expect(
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Call;
use ever_pinler_core::secret::Secret;
use ever_pinler_mail_api::{Address, MessageId};
use ever_pinler_mail_sender_api::testing::{
    Arrived, Bench, FaultyRequest, ServiceAnswer, TellAbout,
};
use ever_pinler_mail_sender_api::{
    DomainName, MailSender, Outgoing, RawRequest, SendKey, SenderLine, Stream,
};
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_test_utils::{TEST_NOW, call_in, two_workspaces};
use mail_parser::{MessageParser, PartKind};
use serde_json::{Map, Value};
use time::OffsetDateTime;

/// The answers of a service by their names, from a file:
///
/// ```json
/// { "about": "…", "answers": { "taken": { "status": 200, "headers": {}, "json": { "id": "{id}" } } } }
/// ```
///
/// `{…}` in a text stands for a value the bench fills in.
#[derive(Debug, Clone)]
pub struct Answers(Map<String, Value>);

/// One answer of the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    /// Its status.
    pub status: u16,
    /// Its headers.
    pub headers: Vec<(String, String)>,
    /// Its body.
    pub body: Vec<u8>,
}

impl Answers {
    /// Reads the file.
    #[must_use]
    pub fn from_file(text: &str) -> Self {
        let file: Value = serde_json::from_str(text).expect("a file in JSON");
        let answers = file.get("answers").and_then(Value::as_object);
        Self(answers.cloned().expect("the file has `answers`"))
    }

    /// The answer of this name, with the values filled in.
    #[must_use]
    pub fn give(&self, name: &str, values: &[(&str, &str)]) -> Said {
        let answer = self.0.get(name);
        let mut answer = answer
            .cloned()
            .unwrap_or_else(|| panic!("the file has no answer `{name}`"));
        fill(&mut answer, values);
        let status = answer.get("status").and_then(Value::as_u64).unwrap_or(200);
        let named = answer.get("headers").and_then(Value::as_object);
        let text = |value: &Value| value.as_str().expect("a text").to_owned();
        let headers = named.into_iter().flatten();
        Said {
            status: u16::try_from(status).expect("a status"),
            headers: headers
                .map(|(name, value)| (name.clone(), text(value)))
                .collect(),
            body: match (answer.get("json"), answer.get("text")) {
                (Some(json), None) => json.to_string().into_bytes(),
                (None, Some(words)) => text(words).into_bytes(),
                _ => panic!("the answer `{name}` has `json` or `text`"),
            },
        }
    }
}

fn fill(value: &mut Value, values: &[(&str, &str)]) {
    match value {
        Value::String(text) => {
            for (name, filled) in values {
                *text = text.replace(&format!("{{{name}}}"), filled);
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|one| fill(one, values)),
        Value::Object(members) => members.values_mut().for_each(|one| fill(one, values)),
        _ => {}
    }
}

/// A mail the service took.
#[derive(Debug, Clone)]
pub struct Taken {
    /// Its id at the service.
    pub id: String,
    /// Our key, which came with it.
    pub key: String,
    /// The mail as it reaches the person.
    pub mail: Arrived,
}

/// A whole mail as the one who gets it reads it. Its recipients and its stream stand beside it, so the caller fills them in.
#[must_use]
pub fn read_whole(bytes: &[u8]) -> Arrived {
    let read = MessageParser::new().parse(bytes).expect("a mail");
    let (mut text, mut html) = (String::new(), None);
    for part in read.parts() {
        let words = part.text().unwrap_or_default().into_owned();
        match part.kind() {
            PartKind::Text => text = words,
            PartKind::Html => html = Some(words),
            _ => {}
        }
    }
    let headers = headers_of(std::str::from_utf8(bytes).expect("text"));
    let is_number = |(name, _): &&(String, String)| name == "Message-ID";
    let number = headers.iter().find(is_number).expect("a number");
    Arrived {
        to: Vec::new(),
        subject: read.subject().unwrap_or_default().to_owned(),
        text,
        html,
        message_id: number.1.clone(),
        headers,
        stream: Stream::Service,
    }
}

/// The headers of a mail, each value on one line.
fn headers_of(mail: &str) -> Vec<(String, String)> {
    let (head, _) = mail.split_once("\r\n\r\n").expect("a head");
    let head = head.replace("\r\n ", " ").replace("\r\n\t", " ");
    let headers = head.split("\r\n").map(|line| {
        let (name, value) = line.split_once(':').expect("a header");
        (name.to_owned(), value.trim().to_owned())
    });
    headers.collect()
}

/// The one header of a request with this name.
#[must_use]
pub fn header<'a>(request: &'a HttpRequest, name: &str) -> &'a str {
    let is_it = |(one, _): &&(String, String)| one == name;
    let found = request.headers.iter().find(is_it);
    found.map(|(_, value)| value.as_str()).expect("a header")
}

/// The body of a request in JSON.
#[must_use]
pub fn body_of(request: &HttpRequest) -> Value {
    serde_json::from_slice(&request.body.0).expect("a body in JSON")
}

/// A call for a workspace.
#[must_use]
pub fn call() -> Call {
    let [workspace, _] = two_workspaces();
    call_in(&workspace)
}

/// A mail under this key, from a person whose name has signs of its own.
#[must_use]
pub fn mail(key: &str) -> Outgoing {
    let address = |text| Address::parse(text).expect("an address");
    Outgoing {
        key: SendKey::parse(key).expect("a key"),
        message_id: MessageId::new(key, "example.com").expect("a number"),
        from: SenderLine {
            name: Some("Ada, \"the\" editor".to_owned()),
            address: address("news@example.com"),
        },
        to: address("bo@example.com"),
        reply_to: Some(address("ada@example.com")),
        subject: "News".to_owned(),
        text: "One line.".to_owned(),
        html: None,
        headers: Vec::new(),
        stream: Stream::Service,
    }
}

/// What is special about one service.
pub trait Service: Send + Sync + 'static {
    /// The plugin.
    fn plugin(&self) -> &dyn Plugin;

    /// The fields of the account.
    fn account(&self) -> Vec<(&'static str, String)>;

    /// The answers of its file.
    fn answers(&self) -> &Answers;

    /// Whether this request hands a mail over.
    fn hands_over(&self, request: &HttpRequest) -> bool;

    /// The mail in such a request. `number` counts the mails of the service from 1.
    fn read(&self, request: &HttpRequest, number: usize) -> Taken;

    /// The name of the answer behind a code. None for a code the service has no answer for.
    fn refusal(&self, code: &str) -> Option<&'static str>;

    /// The answer to every other request, such as a search.
    fn other(&self, request: &HttpRequest, taken: &[Taken]) -> Said;

    /// Whether the service knows a key again and answers a repeated call with the mail it made for the first one.
    fn knows_keys(&self) -> bool {
        false
    }

    /// See [`Bench::asks_for_pauses`].
    fn asks_for_pauses(&self) -> bool;

    /// See [`Bench::domain`].
    fn domain(&self) -> Option<DomainName>;

    /// See [`Bench::request`]. `taken` is the mail it is about.
    fn request(&self, about: TellAbout<'_>, taken: &Taken) -> Option<RawRequest>;

    /// See [`Bench::broken`].
    fn broken(
        &self,
        request: RawRequest,
        fault: FaultyRequest,
        at: OffsetDateTime,
    ) -> Option<RawRequest>;

    /// The fields of the account that are secret.
    fn secrets(&self) -> Vec<String>;
}

#[derive(Default)]
struct State {
    next: VecDeque<ServiceAnswer>,
    taken: Vec<Taken>,
    calls: usize,
    asked: Vec<HttpRequest>,
}

/// The service with its state. A copy shares it.
pub struct Played<S> {
    service: Arc<S>,
    state: Arc<Mutex<State>>,
}

impl<S> Clone for Played<S> {
    fn clone(&self) -> Self {
        Self {
            service: Arc::clone(&self.service),
            state: Arc::clone(&self.state),
        }
    }
}

impl<S: Service> Played<S> {
    /// The service with no mail yet.
    #[must_use]
    pub fn new(service: S) -> Self {
        Self {
            service: Arc::new(service),
            state: Arc::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every request that reached the service, in their order.
    #[must_use]
    pub fn asked(&self) -> Vec<HttpRequest> {
        self.state().asked.clone()
    }

    /// The handle the host gives the plugin for this account, at the time of the tests.
    #[must_use]
    pub fn handle(&self, account: &[(&str, String)]) -> HostHandle {
        let field = |(name, value): &(&str, String)| {
            let is_empty = value.is_empty();
            (!is_empty).then(|| ((*name).to_owned(), Secret::new(value.as_str())))
        };
        let values = account.iter().filter_map(field).collect();
        let id = self.service.plugin().manifest().id;
        HostHandle::builder(id, Arc::new(FixedClock::at(TEST_NOW)))
            .credentials(Credentials::new(values))
            .outbound(Arc::new(self.clone()))
            .build()
    }

    /// The sender the plugin registers, for this account.
    #[must_use]
    pub fn sender_for(&self, account: &[(&str, String)]) -> Arc<dyn MailSender> {
        let mut registrar = Registrar::default();
        self.service.plugin().register(&mut registrar);
        let registrations = registrar.into_registrations();
        let registration = registrations
            .first()
            .expect("the plugin registers a sender");
        let built = (registration.factory)(self.handle(account)).expect("the sender is built");
        built.get::<dyn MailSender>().expect("a sender of mail")
    }

    /// A call goes over https to a host the manifest names.
    fn assert_granted(&self, request: &HttpRequest) {
        let host = request.url.host_str().unwrap_or_default();
        let manifest = self.service.plugin().manifest();
        let names_it = |rule: &HostRule| matches!(rule, HostRule::Named(name) if name == host);
        let is_named = manifest
            .capabilities
            .iter()
            .any(|one| matches!(one, Capability::Http(rules) if rules.iter().any(names_it)));
        assert!(is_named, "the manifest does not name {host}");
        assert_eq!(request.url.scheme(), "https", "a call without encryption");
    }

    fn take(&self, state: &mut State, request: &HttpRequest) -> Said {
        let taken = self.service.read(request, state.taken.len() + 1);
        let known = state.taken.iter().find(|one| one.key == taken.key);
        let known = known.filter(|_| self.service.knows_keys());
        let id = known.map_or_else(|| taken.id.clone(), |one| one.id.clone());
        if known.is_none() {
            state.taken.push(taken);
        }
        self.service.answers().give("taken", &[("id", &id)])
    }

    fn answer(&self, request: &HttpRequest) -> Result<Said, OutboundError> {
        self.assert_granted(request);
        let mut state = self.state();
        state.asked.push(request.clone());
        if !self.service.hands_over(request) {
            return Ok(self.service.other(request, &state.taken));
        }
        let next = state.next.pop_front();
        if next == Some(ServiceAnswer::NotReached) {
            return Err(OutboundError::new(
                Reason::ConnectionRefused,
                "nobody answers",
            ));
        }
        state.calls += 1;
        match next {
            Some(ServiceAnswer::Code(code, pause)) => Ok(self.refuse(code, pause)),
            Some(ServiceAnswer::LoseAnswer) => {
                self.take(&mut state, request);
                Err(OutboundError::new(
                    Reason::ConnectionClosed,
                    "the answer is lost",
                ))
            }
            Some(ServiceAnswer::NotReached) | None => Ok(self.take(&mut state, request)),
        }
    }

    fn refuse(&self, code: &str, pause: Option<u64>) -> Said {
        let name = self.service.refusal(code).expect("a code with an answer");
        let mut said = self.service.answers().give(name, &[]);
        if let Some(seconds) = pause {
            said.headers
                .push(("retry-after".to_owned(), seconds.to_string()));
        }
        said
    }
}

/// A body that arrives in one piece.
struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl<S: Service> Outbound for Played<S> {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let said = self.answer(&request)?;
        Ok(HttpStream {
            status: said.status,
            url: request.url,
            headers: said.headers,
            body: Box::new(Whole(Some(said.body))),
        })
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        panic!("a mail service is not asked for the records of {name}")
    }
}

impl<S: Service> Bench for Played<S> {
    fn sender(&self) -> Arc<dyn MailSender> {
        self.sender_for(&self.service.account())
    }

    fn manifest(&self) -> Manifest {
        self.service.plugin().manifest()
    }

    fn next(&self, answer: ServiceAnswer) -> bool {
        if let ServiceAnswer::Code(code, _) = answer
            && self.service.refusal(code).is_none()
        {
            return false;
        }
        self.state().next.push_back(answer);
        true
    }

    fn arrived(&self) -> Vec<Arrived> {
        let state = self.state();
        state.taken.iter().map(|one| one.mail.clone()).collect()
    }

    fn calls(&self) -> usize {
        self.state().calls
    }

    fn asks_for_pauses(&self) -> bool {
        self.service.asks_for_pauses()
    }

    /// None of these services tells it.
    fn tells_other_values(&self) -> bool {
        false
    }

    fn domain(&self) -> Option<DomainName> {
        self.service.domain()
    }

    fn request(&self, about: TellAbout<'_>) -> Option<RawRequest> {
        let state = self.state();
        let is_it = |one: &&Taken| one.id == about.mail.service_id.as_str();
        let taken = state.taken.iter().find(is_it).expect("a mail it took");
        self.service.request(about, taken)
    }

    fn broken(&self, about: TellAbout<'_>, fault: FaultyRequest) -> Option<RawRequest> {
        let request = self.request(about)?;
        self.service.broken(request, fault, about.at)
    }

    fn secrets(&self) -> Vec<String> {
        self.service.secrets()
    }
}
