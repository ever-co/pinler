// SPDX-License-Identifier: Apache-2.0
//! A provider in memory that speaks plain OAuth 2.0, for tests of a provider without signed tokens. It exchanges codes
//! at its token endpoint as a real provider does, and answers every other call of the holder of an access token with
//! the documents the test writes for the person behind it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError, Reason};
use ring::digest::{SHA256, digest};
use serde_json::{Value, json};
use url::Url;
use url::form_urlencoded::parse;

use super::{Person, Whole};

/// What the provider answers a call of the holder of an access token with: a status and a JSON document.
pub type Documents = dyn Fn(&HttpRequest, &Person) -> (u16, Value) + Send + Sync;

/// The provider. A copy is the same provider.
#[derive(Clone)]
pub struct StandInProvider {
    state: Arc<Mutex<State>>,
    documents: Arc<Documents>,
}

impl std::fmt::Debug for StandInProvider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StandInProvider")
            .finish_non_exhaustive()
    }
}

struct State {
    token: Url,
    client_id: String,
    client_secret: String,
    grants: BTreeMap<String, Grant>,
    people: BTreeMap<String, Person>,
    given: u64,
    refuses_with_ok: bool,
    down: bool,
    reads: BTreeMap<String, u64>,
}

struct Grant {
    person: Person,
    callback: String,
    challenge: Option<String>,
}

impl StandInProvider {
    /// A provider that exchanges codes at `token`, knows this installation by this id and secret, and serves the
    /// documents `documents` writes.
    #[must_use]
    pub fn new(
        token: &str,
        client_id: &str,
        client_secret: &str,
        documents: impl Fn(&HttpRequest, &Person) -> (u16, Value) + Send + Sync + 'static,
    ) -> Self {
        let state = State {
            token: Url::parse(token).expect("an address"),
            client_id: client_id.to_owned(),
            client_secret: client_secret.to_owned(),
            grants: BTreeMap::new(),
            people: BTreeMap::new(),
            given: 0,
            refuses_with_ok: false,
            down: false,
            reads: BTreeMap::new(),
        };
        Self {
            state: Arc::new(Mutex::new(state)),
            documents: Arc::new(documents),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Answers a refused exchange with 200 and an error instead of a token, as some providers do.
    pub fn refuse_with_ok(&self) {
        self.state().refuses_with_ok = true;
    }

    /// Whether it answers no call at all.
    pub fn set_down(&self, down: bool) {
        self.state().down = down;
    }

    /// How often an address was called, without its query.
    #[must_use]
    pub fn reads(&self, address: &str) -> u64 {
        self.state().reads.get(address).copied().unwrap_or_default()
    }

    /// Lets somebody sign in, to which `address` led, and gives the code the browser comes back with.
    #[must_use]
    pub fn visit(&self, address: &Url, person: &Person) -> String {
        let member = |name: &str| {
            let mut members = address.query_pairs();
            members
                .find(|(member, _)| member == name)
                .map(|(_, value)| value.into_owned())
        };
        let grant = Grant {
            person: person.clone(),
            callback: member("redirect_uri").unwrap_or_default(),
            challenge: member("code_challenge"),
        };
        let mut state = self.state();
        state.given += 1;
        let code = format!("stand-in-code-{}", state.given);
        state.grants.insert(code.clone(), grant);
        code
    }

    fn answer(&self, request: &HttpRequest) -> (u16, Value) {
        let mut address = request.url.clone();
        address.set_query(None);
        let mut state = self.state();
        *state.reads.entry(address.to_string()).or_default() += 1;
        if address == state.token {
            return state.token(request);
        }
        let person = access_of(request).and_then(|access| state.people.get(&access).cloned());
        drop(state);
        let Some(person) = person else {
            return (401, json!({"error": "invalid_token"}));
        };
        (self.documents)(request, &person)
    }
}

impl State {
    fn token(&mut self, request: &HttpRequest) -> (u16, Value) {
        let sent: BTreeMap<String, String> = parse(&request.body.0).into_owned().collect();
        let is_known = sent.get("client_id") == Some(&self.client_id)
            && sent.get("client_secret") == Some(&self.client_secret);
        if !is_known {
            return self.refused(401, "invalid_client");
        }
        let code = sent.get("code").cloned().unwrap_or_default();
        let Some(grant) = self.grants.remove(&code) else {
            return self.refused(400, "invalid_grant");
        };
        let verifier = sent.get("code_verifier").map_or_default(String::as_str);
        let challenge = URL_SAFE_NO_PAD.encode(digest(&SHA256, verifier.as_bytes()));
        let is_tied = grant
            .challenge
            .as_ref()
            .is_none_or(|asked| *asked == challenge);
        let is_back = sent.get("redirect_uri") == Some(&grant.callback);
        if !is_tied || !is_back {
            return self.refused(400, "invalid_grant");
        }
        self.given += 1;
        let access = format!("stand-in-access-{}", self.given);
        self.people.insert(access.clone(), grant.person);
        (200, json!({"access_token": access, "token_type": "bearer"}))
    }

    fn refused(&self, status: u16, error: &str) -> (u16, Value) {
        let status = if self.refuses_with_ok { 200 } else { status };
        (status, json!({"error": error}))
    }
}

/// The access token of a call: the bearer, or the token a call names to have it inspected.
fn access_of(request: &HttpRequest) -> Option<String> {
    let header = request
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("authorization"));
    let bearer = header.and_then(|(_, value)| value.strip_prefix("Bearer "));
    if let Some(bearer) = bearer {
        return Some(bearer.to_owned());
    }
    let mut members = request.url.query_pairs();
    let inspected = members.find(|(name, _)| name == "input_token");
    inspected.map(|(_, value)| value.into_owned())
}

#[async_trait]
impl Outbound for StandInProvider {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        if self.state().down {
            return Err(OutboundError::new(
                Reason::ConnectionRefused,
                "the stand-in provider is down",
            ));
        }
        let (status, body) = self.answer(&request);
        Ok(HttpStream {
            status,
            url: request.url,
            headers: vec![("content-type".to_owned(), "application/json".to_owned())],
            body: Box::new(Whole(Some(body.to_string().into_bytes()))),
        })
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}
