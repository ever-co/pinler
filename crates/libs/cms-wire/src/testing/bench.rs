// SPDX-License-Identifier: Apache-2.0
//! A made-up site that keeps posts, and the bench of the suite of `publish.target@1` over it. A plugin's test writes how
//! its content system answers; how a request fails is the same for all of them.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_plugin_api::host::Credentials;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Method, Outbound, OutboundError, Reason, Redirects,
};
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_publish_target_api::testing::conformance::{Bench, SignedIn};
use ever_pinler_publish_target_api::testing::{
    COVER_URL, NO_ROUTE, Posts, SAID, Situation, StoredPost,
};
use ever_pinler_publish_target_api::{Post, PostStatus, PublishTarget, REQUEST_SECONDS};
use serde_json::{Value, json};
use url::Url;

use super::{host, target};
use crate::ANSWER_BYTES;

/// Where the made-up site stands.
pub const SITE: &str = "https://blog.example.com/news";
/// The bytes of the picture at [`COVER_URL`], a JPEG by its type.
pub const PICTURE: &[u8] = b"a made-up picture";

/// How a content system answers, and what it holds.
pub trait MadeUpSite: Send + 'static {
    /// Whether the request is signed in.
    fn knows(&self, request: &HttpRequest) -> bool;
    /// The sign-in of the account behind a request, in the forms a site could say back besides the one that was sent.
    fn sign_in(&self) -> Vec<String>;
    /// Answers a request that is signed in. `path` is what follows the folder of the site, without the query.
    fn answer(&mut self, request: &HttpRequest, path: &str) -> (u16, Value);
    /// The body that says this.
    fn saying(&self, message: &str) -> Value;
    /// The posts it holds. Somebody at the site writes, edits and deletes them there.
    fn posts(&mut self) -> &mut Posts;
}

struct State<S> {
    site: S,
    next: Option<Situation>,
    next_change: Option<Situation>,
    arrived: usize,
    /// Every token and every packed sign-in that was sent.
    heard: Vec<String>,
    said_back: usize,
}

/// The made-up site behind the client of the host.
struct Web<S>(Mutex<State<S>>);

impl<S> Web<S> {
    fn state(&self) -> MutexGuard<'_, State<S>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn check_limits(request: &HttpRequest, max_bytes: u64) {
    let options = &request.options;
    assert!(options.timeout_ms <= REQUEST_SECONDS * 1_000);
    assert_eq!(options.max_bytes, max_bytes);
    assert_eq!(options.redirects, Redirects::Return);
    assert_eq!(options.allowed_hosts, None, "no private network is opened");
}

/// What a site answers: a status and a body, with its type.
type Answered = (u16, &'static str, Vec<u8>);

fn in_json(status: u16, body: &Value) -> Answered {
    let body = body.to_string().into_bytes();
    (status, "application/json", body)
}

impl<S: MadeUpSite> Web<S> {
    fn answer(&self, request: &HttpRequest) -> Result<Answered, OutboundError> {
        check_limits(request, ANSWER_BYTES);
        let site = Url::parse(SITE).expect("an address");
        assert_eq!(request.url.origin(), site.origin(), "{request:?}");
        let path = request.url.path().strip_prefix(site.path());
        let path = path.expect("a route in the folder of the site");
        let mut state = self.state();
        let mut situation = state.next.take();
        if request.method != Method::Get {
            situation = state.next_change.take().or(situation);
        }
        let failed = |reason| Err(OutboundError::new(reason, "made up"));
        match situation {
            Some(Situation::Unreachable) => return failed(Reason::ConnectionRefused),
            Some(Situation::NotPublic) => return failed(Reason::AddressNotPublic),
            _ => state.arrived += 1,
        }
        let mut headers = request.headers.iter();
        let signed = headers.find(|(name, _)| name == "authorization");
        let signed = signed.map_or_default(|(_, value)| value.clone());
        let token = signed.split(' ').next_back().unwrap_or_default().to_owned();
        if !state.heard.contains(&token) {
            state.heard.push(token.clone());
        }
        if let Some(Situation::Status(status)) = situation {
            return Ok(in_json(status, &state.site.saying(SAID)));
        }
        if situation == Some(Situation::Gateway) {
            return Ok(in_json(404, &json!({ "message": NO_ROUTE })));
        }
        if let Some(Situation::Page(status)) = situation {
            return Ok((status, "text/html", b"<h1>Welcome</h1>".to_vec()));
        }
        if let Some(Situation::Repeats(status)) = situation {
            state.said_back += 1;
            let mut forms = state.site.sign_in();
            forms.push(token);
            let form = &forms[state.said_back / 2 % forms.len()];
            let body = state.site.saying(&format!("You sent {form} to us."));
            return Ok(in_json(status, &body));
        }
        if !state.site.knows(request) {
            return Ok(in_json(401, &state.site.saying("Unknown user.")));
        }
        if situation == Some(Situation::StaysLive) {
            state.site.posts().put_the_next_live();
        }
        let (status, body) = state.site.answer(request, path);
        match situation {
            Some(Situation::LoseAnswer) => failed(Reason::ConnectionClosed),
            Some(Situation::NoPost) => Ok(in_json(status, &json!({}))),
            _ => Ok(in_json(status, &body)),
        }
    }
}

struct Whole(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for Whole {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

fn stream(request: &HttpRequest, status: u16, kind: &str, body: Vec<u8>) -> HttpStream {
    HttpStream {
        status,
        url: request.url.clone(),
        headers: vec![("content-type".to_owned(), kind.to_owned())],
        body: Box::new(Whole(Some(body))),
    }
}

#[async_trait]
impl<S: MadeUpSite> Outbound for Web<S> {
    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        if request.url.as_str() == COVER_URL {
            let is_signed = request
                .headers
                .iter()
                .any(|(name, _)| name == "authorization");
            assert!(!is_signed, "the sign-in goes to the site alone");
            return Ok(stream(&request, 200, "image/jpeg", PICTURE.to_vec()));
        }
        let (status, kind, body) = self.answer(&request)?;
        Ok(stream(&request, status, kind, body))
    }

    async fn text_records(&self, name: &str) -> Result<Vec<String>, OutboundError> {
        Err(OutboundError::new(Reason::NameNotFound, name))
    }
}

/// The bench of a plugin over its made-up site.
pub struct SiteBench<P, S> {
    plugin: P,
    web: Arc<Web<S>>,
    account: fn(SignedIn) -> Option<Credentials>,
    secrets: Vec<String>,
}

impl<P: Plugin, S: MadeUpSite> SiteBench<P, S> {
    /// `account` gives the credentials for each case, and `secrets` what in them nobody may read.
    pub fn new(
        plugin: P,
        site: S,
        account: fn(SignedIn) -> Option<Credentials>,
        secrets: &[&str],
    ) -> Self {
        let secrets: Vec<String> = secrets.iter().map(|one| (*one).to_owned()).collect();
        let state = State {
            site,
            next: None,
            next_change: None,
            arrived: 0,
            heard: Vec::new(),
            said_back: 0,
        };
        let web = Arc::new(Web(Mutex::new(state)));
        Self {
            plugin,
            web,
            account,
            secrets,
        }
    }
}

impl<P: Plugin, S: MadeUpSite> Bench for SiteBench<P, S> {
    fn target(&self, signed_in: SignedIn) -> Arc<dyn PublishTarget> {
        let account = (self.account)(signed_in);
        let web = Arc::clone(&self.web) as Arc<dyn Outbound>;
        target(&self.plugin, host(&self.plugin, account, false, web))
    }

    fn manifest(&self) -> Manifest {
        self.plugin.manifest()
    }

    fn origin(&self) -> String {
        let site = Url::parse(SITE).expect("an address");
        site.origin().ascii_serialization()
    }

    fn secrets(&self) -> Vec<String> {
        let mut all = self.secrets.clone();
        all.extend(self.web.state().heard.iter().cloned());
        all
    }

    fn next(&self, situation: Situation) {
        self.web.state().next = Some(situation);
    }

    fn next_change(&self, situation: Situation) {
        self.web.state().next_change = Some(situation);
    }

    fn posts(&self) -> Vec<StoredPost> {
        self.web.state().site.posts().all().to_vec()
    }

    fn write(&self, post: Post) -> String {
        let mut state = self.web.state();
        state.site.posts().add(post, PostStatus::Publish).id
    }

    fn edit(&self, id: &str, change: &dyn Fn(&mut StoredPost)) {
        self.web.state().site.posts().edit(id, change);
    }

    fn delete(&self, id: &str) {
        self.web.state().site.posts().delete(id);
    }

    fn arrived(&self) -> usize {
        self.web.state().arrived
    }
}
