// SPDX-License-Identifier: Apache-2.0
//! The program as an operator starts it, on free ports over a database of its own, and the browser of a person at it.

use std::collections::HashMap;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use ever_pinler_core::env::Env;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_metrics::{LogFormat, start_log};
use ever_pinler_plugin_host::{Registry, migration_set};
use ever_pinler_server::{Role, Running, StartError, product, start};
use serde_json::Value;
use url::Url;

use crate::common::{Answer, config, send};

/// Where people open the app, as the operator set it.
pub(crate) const APP: &str = "http://localhost:4311";

/// The cookie of a person who signed in.
const SESSION: &str = "pinler-id.session_token";
/// The cookie of the workspace a person chose.
const WORKSPACE: &str = "pinler_workspace";

/// The server.
pub(crate) struct Server {
    running: Running,
    _database: TestDatabase,
}

impl Server {
    /// Starts it with these modules and plugins, and with what the operator set.
    pub(crate) async fn start(registry: &Registry, settings: &[(&str, &str)]) -> Self {
        let started = Self::try_start(registry, settings).await;
        started.expect("a server")
    }

    pub(crate) async fn try_start(
        registry: &Registry,
        settings: &[(&str, &str)],
    ) -> Result<Self, StartError> {
        // A test that fails shows what the server said. A second server of the same test finds the log there.
        let _ = start_log(LogFormat::Text, "warn");
        let database = TestDatabase::migrated([migration_set()]).await;
        let addresses = database.addresses();
        let mut variables = vec![
            ("DATABASE_URL", addresses.owner.as_str()),
            ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
            ("PINLER_PUBLIC_URL", APP),
        ];
        variables.extend(settings);
        let pairs = variables.iter();
        let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let env: Env<HashMap<String, String>> = Env::from_source(pairs.collect());
        let config = config(&variables);
        let parts = product(&config, &env, registry).await?;
        let running = start(&config, parts).await?;
        Ok(Self {
            running,
            _database: database,
        })
    }

    pub(crate) async fn stop(self) {
        assert!(self.running.stop().await, "the server stops in time");
    }

    /// A browser nobody signed in with.
    pub(crate) fn browser(&self) -> Browser<'_> {
        Browser {
            server: self,
            session: None,
            workspace: None,
            opened_in: None,
        }
    }

    /// Asks the API with a key.
    pub(crate) async fn with_key(
        &self,
        key: &str,
        (method, path): (Method, &str),
        body: &Value,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        let request = request
            .header("authorization", format!("Bearer {key}"))
            .header("content-type", "application/json")
            .body(Body::from(body.to_string()));
        let api = self.running.address(Role::Api).expect("an address");
        read(&send(api, request.expect("a request")).await)
    }
}

fn read(answer: &Answer) -> (StatusCode, Value) {
    let body = serde_json::from_str(&answer.text).unwrap_or(Value::Null);
    (answer.status, body)
}

/// The value of this cookie in an answer, when the answer sets it.
fn cookie(answer: &Answer, name: &str) -> Option<String> {
    let mut cookies = answer.headers.get_all("set-cookie").iter();
    cookies.find_map(|cookie| {
        let value = cookie.to_str().ok()?.strip_prefix(name)?;
        let value = value.strip_prefix('=')?.split(';').next()?;
        Some(value.to_owned())
    })
}

/// The browser of a person, with the session it holds and the workspace they chose.
pub(crate) struct Browser<'a> {
    server: &'a Server,
    session: Option<String>,
    workspace: Option<String>,
    /// The workspace the page in front was opened in.
    opened_in: Option<String>,
}

impl Browser<'_> {
    /// Loads the app, which names the workspace it was opened in with every call from then on.
    pub(crate) async fn loads_the_app(&mut self) {
        let (status, boot) = self.get("/api/boot").await;
        assert_eq!(status, StatusCode::OK, "{boot}");
        self.opened_in = boot["workspace"].as_str().map(str::to_owned);
        assert!(self.opened_in.is_some(), "it names no workspace: {boot}");
    }

    pub(crate) async fn get(&self, path: &str) -> (StatusCode, Value) {
        let request = Request::get(path);
        read(&self.send(request, Body::empty()).await)
    }

    /// What a page of the app sends.
    pub(crate) async fn post(&self, path: &str, body: &Value) -> (StatusCode, Value) {
        self.ask(Method::POST, path, body).await
    }

    pub(crate) async fn ask(
        &self,
        method: Method,
        path: &str,
        body: &Value,
    ) -> (StatusCode, Value) {
        let request = Request::builder().method(method).uri(path);
        if body.is_null() {
            return read(&self.send(request, Body::empty()).await);
        }
        let request = request.header("content-type", "application/json");
        read(&self.send(request, Body::from(body.to_string())).await)
    }

    /// Works in another workspace from now on, or gives back why not.
    pub(crate) async fn chooses(&mut self, path: &str, choice: &Value) -> Result<(), Value> {
        let request = Request::post(path).header("content-type", "application/json");
        let answer = self.send(request, Body::from(choice.to_string())).await;
        if !answer.status.is_success() {
            return Err(read(&answer).1);
        }
        self.workspace = cookie(&answer, WORKSPACE).filter(|name| !name.is_empty());
        Ok(())
    }

    /// Opens a link of a letter, keeps the session that came with the answer, and gives back where the answer leads.
    pub(crate) async fn opens(&mut self, link: &Url) -> Url {
        assert_eq!(link.origin().ascii_serialization(), APP, "a link to here");
        let path = format!("{}?{}", link.path(), link.query().unwrap_or_default());
        let answer = self.send(Request::get(path), Body::empty()).await;
        if let Some(session) = cookie(&answer, SESSION) {
            self.session = Some(session);
        }
        let place = answer.headers.get("location").expect("a redirect");
        let here = Url::parse(APP).expect("an address");
        here.join(place.to_str().expect("a text")).expect("a place")
    }

    /// Whether somebody is signed in here.
    pub(crate) fn holds_a_session(&self) -> bool {
        self.session.is_some()
    }

    async fn send(&self, mut request: axum::http::request::Builder, body: Body) -> Answer {
        request = request.header("origin", APP);
        if let Some(opened_in) = &self.opened_in {
            request = request.header("x-pinler-page-workspace", opened_in);
        }
        let kept = [(SESSION, &self.session), (WORKSPACE, &self.workspace)];
        let kept = kept.into_iter().filter_map(|(name, value)| {
            let value = value.as_ref()?;
            Some(format!("{name}={value}"))
        });
        let kept: Vec<String> = kept.collect();
        if !kept.is_empty() {
            request = request.header("cookie", kept.join("; "));
        }
        let web = self.server.running.address(Role::Web);
        let request = request.body(body).expect("a request");
        send(web.expect("an address"), request).await
    }
}
