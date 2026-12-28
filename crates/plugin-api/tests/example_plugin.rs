// SPDX-License-Identifier: Apache-2.0
//! A whole plugin, as small as one can be: a contract, a manifest, a factory and one call to another server.
#![expect(clippy::expect_used, reason = "a test stops where it fails")]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ever_pinler_core::clock::{Clock, FixedClock};
use ever_pinler_core::contract::{Answer, Call, CallError, Contract, Failure};
use ever_pinler_core::id::CallId;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::{async_trait, contract};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::outbound::{
    BodyReader, HttpRequest, HttpStream, Outbound, OutboundError,
};
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, Verified, registration_problems};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema, Field};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule, Version};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

/// A word to look up.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Word {
    /// The word.
    pub word: String,
}

/// What a dictionary says about it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Meaning {
    /// The meanings, the most common first.
    pub meanings: Vec<String>,
}

contract! {
    /// Looks words up.
    pub trait Dictionary = "example.dictionary" @ 1, Connection {
        /// Looks one word up.
        fn look_up(Word) -> Meaning as "look-up", resend Never;
    }
}

/// The plugin: what it declares and how it is built.
struct ExamplePlugin;

#[async_trait]
impl Plugin for ExamplePlugin {
    fn manifest(&self) -> Manifest {
        let look_up = Offer::new("look-up", "Looks one word up.")
            .fields(vec![Field::text("word", "Word").required()])
            .metering(Metering::PerRun);
        Manifest::plugin(
            PluginId::from_static("example.dictionary"),
            "Example dictionary",
            "Looks words up in a dictionary.",
            Version::new(1, 0, 0),
        )
        .offers::<dyn Dictionary>(vec![look_up])
        .env(EnvVar::optional("PINLER_EXAMPLE_KEY", "The key for every workspace.").secret())
        .credentials(CredentialsSchema::new(vec![
            CredentialField::secret("apiKey", "API key").or_variable("PINLER_EXAMPLE_KEY"),
        ]))
        .capability(Capability::Secrets(vec!["apiKey".into()]))
        .capability(Capability::Http(vec![HostRule::Named(
            "api.example.com".into(),
        )]))
        .settings(vec![
            Field::whole_number("limit", "Meanings", 1, 10).default(3),
        ])
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn Dictionary>(|host| Ok(Arc::new(ExampleDictionary::new(host)?)));
    }

    async fn verify(&self, host: HostHandle) -> Answer<Verified> {
        let answer = host.http()?.send(search(&host, "word")?).await?;
        if answer.is_success() {
            return Ok(Verified::Works { note: None });
        }
        Ok(Verified::Refused {
            sentence: "The dictionary refused this key. Create a new one there.".to_owned(),
        })
    }
}

#[derive(Deserialize)]
struct Settings {
    limit: usize,
}

struct ExampleDictionary {
    host: HostHandle,
    settings: Settings,
}

impl ExampleDictionary {
    fn new(host: HostHandle) -> Answer<Self> {
        let settings = host.settings()?;
        Ok(Self { host, settings })
    }
}

fn search(host: &HostHandle, word: &str) -> Answer<HttpRequest> {
    let mut url = Url::parse("https://api.example.com/search")
        .map_err(|error| CallError::permanent("bad_address", error.to_string()))?;
    url.query_pairs_mut().append_pair("q", word);
    let key = host.secret("apiKey")?.reveal();
    Ok(HttpRequest::get(url).header("authorization", format!("Bearer {key}")))
}

#[async_trait]
impl Dictionary for ExampleDictionary {
    async fn look_up(&self, _: &Call, input: Word) -> Answer<Meaning> {
        let request = search(&self.host, &input.word)?;
        let answer = self.host.http()?.send(request).await?;
        if answer.status == 429 {
            return Err(CallError::retry("too_many", "the dictionary is busy").wait(60));
        }
        let mut found: Meaning = serde_json::from_slice(&answer.body.0)
            .map_err(|error| CallError::permanent("bad_answer", error.to_string()))?;
        found.meanings.truncate(self.settings.limit);
        Ok(found)
    }
}

/// Stands in for the guarded client and remembers what was asked.
struct FakeOutbound {
    status: u16,
    asked: Mutex<Vec<HttpRequest>>,
}

impl FakeOutbound {
    fn answering(status: u16) -> Arc<Self> {
        Arc::new(Self {
            status,
            asked: Mutex::new(Vec::new()),
        })
    }
}

struct OnePiece(Option<Vec<u8>>);

#[async_trait]
impl BodyReader for OnePiece {
    async fn next(&mut self) -> Result<Option<Vec<u8>>, OutboundError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl Outbound for FakeOutbound {
    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }

    async fn open(&self, request: HttpRequest) -> Result<HttpStream, OutboundError> {
        let url = request.url.clone();
        self.asked.lock().expect("the list").push(request);
        let body = json!({ "meanings": ["one", "two", "three", "four"] });
        Ok(HttpStream {
            status: self.status,
            url,
            headers: Vec::new(),
            body: Box::new(OnePiece(Some(body.to_string().into_bytes()))),
        })
    }
}

fn clock() -> Arc<dyn Clock> {
    Arc::new(FixedClock::at(OffsetDateTime::UNIX_EPOCH))
}

/// What the host does: settings checked and filled in, the parts that were granted, and the factory.
fn built(outbound: Arc<FakeOutbound>) -> Arc<dyn Dictionary> {
    let manifest = ExamplePlugin.manifest();
    let host = HostHandle::builder(manifest.id.clone(), clock())
        .settings(manifest.settings.with_defaults(serde_json::Map::new()))
        .credentials([("apiKey", "made-up-key")])
        .outbound(outbound)
        .build();
    let mut registrar = Registrar::default();
    ExamplePlugin.register(&mut registrar);
    let registration = registrar.into_registrations().remove(0);
    let built = (registration.factory)(host).expect("a dictionary");
    built.get::<dyn Dictionary>().expect("the same contract")
}

fn call() -> Call {
    Call::new(CallId(Uuid::nil()), OffsetDateTime::UNIX_EPOCH)
}

fn word() -> Word {
    Word {
        word: "pin".to_owned(),
    }
}

#[test]
fn the_manifest_is_sound_and_matches_what_is_registered() {
    let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
    let problems = ExamplePlugin.manifest().problems(&platform);
    assert_eq!(problems, Vec::<String>::new());
    assert_eq!(registration_problems(&ExamplePlugin), Vec::<String>::new());
}

#[tokio::test]
async fn it_calls_out_through_the_host_and_keeps_to_its_settings() {
    let outbound = FakeOutbound::answering(200);
    let found = built(Arc::clone(&outbound)).look_up(&call(), word()).await;
    assert_eq!(found.expect("an answer").meanings, ["one", "two", "three"]);
    let asked = outbound.asked.lock().expect("the list");
    assert_eq!(asked[0].url.query(), Some("q=pin"));
    let headers: BTreeMap<_, _> = asked[0].headers.iter().cloned().collect();
    assert_eq!(headers["authorization"], "Bearer made-up-key");
}

#[tokio::test]
async fn it_works_the_same_behind_the_json_form() {
    let endpoint = <dyn Dictionary as Contract>::endpoint(built(FakeOutbound::answering(200)));
    let remote = <dyn Dictionary as Contract>::remote(endpoint);
    let found = remote.look_up(&call(), word()).await.expect("an answer");
    assert_eq!(found.meanings.len(), 3);

    let endpoint = <dyn Dictionary as Contract>::endpoint(built(FakeOutbound::answering(429)));
    let remote = <dyn Dictionary as Contract>::remote(endpoint);
    let refused = remote.look_up(&call(), word()).await.expect_err("busy");
    assert_eq!(
        (refused.kind, refused.wait_seconds),
        (Failure::Retry, Some(60))
    );
}

#[tokio::test]
async fn without_the_grant_it_stops_and_says_what_is_missing() {
    let host = HostHandle::builder(ExamplePlugin.manifest().id, clock())
        .credentials([("apiKey", "made-up-key")])
        .build();
    let refused = ExamplePlugin.verify(host).await.expect_err("no client");
    assert_eq!(refused.code, "not_granted");
    assert!(refused.log.contains("net.http"), "{}", refused.log);
}
