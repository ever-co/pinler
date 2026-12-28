// SPDX-License-Identifier: Apache-2.0
//! A made-up GitHub API in memory, answering over the client a plugin is given: repositories with branches, commits
//! and files, forks, pull requests and issues, and the failures a test asks for. It knows the routes the plugin calls
//! and nothing else, so a wrong route fails the test.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::env::Env;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Method, Outbound, OutboundError, Reason,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_source_github::{API_URL, GitHub, READ_TOKEN};
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_source_control_api::testing::conformance::{Bench, Sample, Situation};
use serde_json::{Value, json};
use time::macros::datetime;

pub(crate) const ORIGIN: &str = "https://code.example.test";
pub(crate) const TOKEN: &str = "made-up-github-token";
pub(crate) const READ: &str = "made-up-read-token";
pub(crate) const LOGIN: &str = "ada-example";
pub(crate) const UPSTREAM: &str = "lists/awesome-salons";
pub(crate) const PATH: &str = "README.md";
pub(crate) const CONTENT: &str =
    "# Awesome salons\n\n- [Salon One](https://salon-one.example.com) - Cuts\n";
const ABSENT: &str = "lists/not-there";
const CREATED: &str = "2026-12-21T10:00:00Z";
/// The title of the issue the suite looks for when an answer lacks what a step needs.
const REFUSED_TITLE: &str = "Add a refused salon";

/// The handle the host gives the plugin for a workspace with this token, reading with the operator's token, through
/// `outbound`.
pub(crate) fn handle(token: Option<&str>, outbound: Arc<dyn Outbound>) -> HostHandle {
    let mut account = BTreeMap::new();
    if let Some(token) = token {
        account.insert("token".to_owned(), Secret::new(token));
        account.insert("login".to_owned(), Secret::new(LOGIN));
    }
    let settings: std::collections::HashMap<String, String> = [
        (API_URL.to_owned(), ORIGIN.to_owned()),
        (READ_TOKEN.to_owned(), READ.to_owned()),
    ]
    .into();
    let env = Env::from_source(settings).declared(&GitHub.manifest().env);
    let clock = Arc::new(FixedClock::at(datetime!(2026-12-21 10:00 UTC)));
    HostHandle::builder(GitHub.manifest().id, clock)
        .env(env.expect("the declared settings"))
        .credentials(Credentials::new(account))
        .outbound(outbound)
        .build()
}

/// The plugin as the host builds it with [`handle`].
pub(crate) fn source(token: Option<&str>, outbound: Arc<dyn Outbound>) -> Arc<dyn SourceControl> {
    let host = handle(token, outbound);
    let mut registrar = Registrar::default();
    GitHub.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let registration = registrations.first().expect("a source");
    let built = (registration.factory)(host).expect("the source is built");
    built
        .get::<dyn SourceControl>()
        .expect("a source-control host")
}

/// The suite's bench: the made-up API, and the plugin connected with the sample account.
pub(crate) struct GitHubBench(pub(crate) Arc<MadeUp>);

#[async_trait]
impl Bench for GitHubBench {
    fn source(&self) -> Arc<dyn SourceControl> {
        source(Some(TOKEN), self.0.clone())
    }

    fn host(&self) -> String {
        "GitHub".to_owned()
    }

    fn sample(&self) -> Sample {
        Sample {
            upstream: UPSTREAM.to_owned(),
            default_branch: "main".to_owned(),
            path: PATH.to_owned(),
            content: CONTENT.to_owned(),
            login: LOGIN.to_owned(),
            absent: ABSENT.to_owned(),
        }
    }

    async fn next(&self, situation: Situation) -> bool {
        let mut world = self.0.world();
        if situation == Situation::LoseAnswer {
            world.lose = true;
        } else {
            world.next = Some(situation);
        }
        true
    }
}

/// The made-up API.
#[derive(Default)]
pub(crate) struct MadeUp {
    world: Mutex<World>,
}

#[derive(Default)]
struct World {
    next: Option<Situation>,
    /// The next change is done and its answer lost.
    lose: bool,
    repos: BTreeMap<String, Repo>,
    /// The files of each commit, by path: their version and text.
    commits: BTreeMap<String, BTreeMap<String, (String, String)>>,
    made: u64,
    /// What was asked, in order: the method, the route and the authorization.
    asked: Vec<(String, String, Option<String>)>,
}

#[derive(Clone)]
struct Repo {
    default_branch: String,
    branches: BTreeMap<String, String>,
    /// The commits it holds: a branch starts only at one of them.
    known: BTreeSet<String>,
    parent: Option<String>,
    threads: Vec<Row>,
}

#[derive(Clone)]
struct Row {
    number: u64,
    title: String,
    creator: String,
    open: bool,
    /// The head of a pull request: its label, its branch and its base.
    pull: Option<(String, String, String)>,
}

impl MadeUp {
    /// The sample: one list with one file, by an owner who is not the account.
    pub(crate) fn sample() -> Arc<Self> {
        let made = Self::default();
        {
            let mut world = made.world();
            let files = BTreeMap::from([(PATH.to_owned(), (world.version(), CONTENT.to_owned()))]);
            let commit = world.commit(files);
            let repo = Repo {
                default_branch: "main".to_owned(),
                known: BTreeSet::from([commit.clone()]),
                branches: BTreeMap::from([("main".to_owned(), commit)]),
                parent: None,
                threads: Vec::new(),
            };
            world.repos.insert(UPSTREAM.to_owned(), repo);
        }
        Arc::new(made)
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The numbers and titles of the pull requests of a repository.
    pub(crate) fn pulls(&self, name: &str) -> Vec<(u64, String)> {
        let world = self.world();
        let threads = world
            .repos
            .get(name)
            .map_or_default(|repo| repo.threads.clone());
        let pulls = threads.into_iter().filter(|row| row.pull.is_some());
        pulls.map(|row| (row.number, row.title)).collect()
    }

    /// Every call, as `METHOD route` with the token it carried.
    pub(crate) fn asked(&self) -> Vec<(String, String, Option<String>)> {
        self.world().asked.clone()
    }
}

impl World {
    fn version(&mut self) -> String {
        self.made += 1;
        format!("{:040x}", self.made)
    }

    fn commit(&mut self, files: BTreeMap<String, (String, String)>) -> String {
        let sha = self.version();
        self.commits.insert(sha.clone(), files);
        sha
    }

    /// The situation of this call. A lost answer waits for a call that changes something.
    fn situation(&mut self, method: Method) -> Option<Situation> {
        if let Some(next) = self.next.take() {
            return Some(next);
        }
        let changes = method != Method::Get;
        if changes && self.lose {
            self.lose = false;
            return Some(Situation::LoseAnswer);
        }
        None
    }
}

/// An answer of the made-up API.
struct Said {
    status: u16,
    body: Value,
    headers: Vec<(String, String)>,
}

fn said(status: u16, body: Value) -> Said {
    Said {
        status,
        body,
        headers: Vec::new(),
    }
}

fn not_found() -> Said {
    said(404, json!({ "message": "Not Found" }))
}

fn unprocessable(message: &str) -> Said {
    said(422, json!({ "message": message }))
}

/// What a call asked: its method, its route in parts, its query, its token and its body.
struct Asked {
    method: Method,
    parts: Vec<String>,
    query: BTreeMap<String, String>,
    token: Option<String>,
    body: Value,
}

impl Asked {
    fn of(request: &HttpRequest) -> Self {
        let path = request.url.path().strip_prefix('/').unwrap_or_default();
        let parts = path.split('/').map(decode).collect();
        let query = request
            .url
            .query_pairs()
            .map(|(key, value)| (key.into_owned(), value.into_owned()));
        let authorization = request
            .headers
            .iter()
            .find(|(name, _)| name == "authorization");
        let token =
            authorization.and_then(|(_, value)| value.strip_prefix("Bearer ").map(str::to_owned));
        Self {
            method: request.method,
            parts,
            query: query.collect(),
            token,
            body: serde_json::from_slice(&request.body.0).unwrap_or(Value::Null),
        }
    }

    fn is_account(&self) -> bool {
        self.token.as_deref() == Some(TOKEN)
    }
}

fn decode(part: &str) -> String {
    let bytes = part.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = (bytes[at] == b'%')
            .then(|| part.get(at + 1..at + 3))
            .flatten();
        if let Some(byte) = hex.and_then(|hex| u8::from_str_radix(hex, 16).ok()) {
            decoded.push(byte);
            at += 3;
        } else {
            decoded.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// A body that comes whole.
struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

mod routes;

#[async_trait]
impl Outbound for MadeUp {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let asked = Asked::of(&request);
        let mut world = self.world();
        let route = request.url.path().to_owned();
        let method = format!("{:?}", request.method).to_uppercase();
        world.asked.push((method, route, asked.token.clone()));
        let situation = world.situation(request.method);
        let answer = match situation {
            Some(Situation::Unreachable) => {
                return Err(OutboundError::new(
                    Reason::ConnectionRefused,
                    "made-up: unreachable",
                ));
            }
            Some(Situation::TooLarge) => {
                return Err(OutboundError::new(
                    Reason::TooLarge,
                    "made-up: past the limit",
                ));
            }
            Some(Situation::Status(status)) => said(status, json!({ "message": "made-up answer" })),
            Some(Situation::Limited) => Said {
                headers: vec![("x-ratelimit-remaining".to_owned(), "0".to_owned())],
                ..said(403, json!({ "message": "made-up answer" }))
            },
            Some(Situation::Incomplete) => incomplete(&asked),
            Some(Situation::LoseAnswer) => {
                drop(world.answer(&asked));
                return Err(OutboundError::new(
                    Reason::TimedOut,
                    "made-up: the answer was lost",
                ));
            }
            None => world.answer(&asked),
        };
        drop(world);
        let body = answer.body.to_string().into_bytes();
        let mut headers = vec![("content-type".to_owned(), "application/json".to_owned())];
        headers.extend(answer.headers);
        Ok(HttpStream {
            status: answer.status,
            url: request.url.clone(),
            headers,
            body: Box::new(Whole(Some(body))),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

/// An answer without what the step needs: a list of one empty row, or an empty object.
fn incomplete(asked: &Asked) -> Said {
    let last = asked.parts.last().map(String::as_str);
    let listed = asked.method == Method::Get && asked.query.contains_key("state");
    match (listed, last) {
        (true, Some("pulls")) => said(200, json!([{}])),
        (true, Some("issues")) => said(
            200,
            json!([{ "title": REFUSED_TITLE, "created_at": "2100-01-01T00:00:00Z" }]),
        ),
        _ => said(200, json!({})),
    }
}
