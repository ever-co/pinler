// SPDX-License-Identifier: Apache-2.0
//! The model of one account. Every answer is streamed, as the old writing model streamed it so that a long one never
//! reaches the limit of a request; `complete` reads the same stream and keeps only its end.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing, Pieces};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelError, ModelInfo,
    NOT_CONNECTED, Piece, SchemaSupport,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Method, Outbound};
use url::Url;

use crate::wire::{ModelsPage, VERSION};
use crate::{DEFAULT_MODEL, HOST, KEY_FIELD, MODEL_FIELD, failure, stream, wire};

/// The longest wait for an answer, as the old writing model waited.
const LONGEST_MS: u64 = 10 * 60_000;
/// The shortest wait a call is given, even near its deadline.
const SHORTEST_MS: u64 = 1_000;
/// The largest answer read.
const LARGEST_ANSWER: u64 = 16 * 1024 * 1024;
/// The most models one page lists.
const PAGE: &str = "1000";
/// The most pages of models read.
const MOST_PAGES: usize = 10;

/// The models of Anthropic, through one account.
pub struct Claude {
    host: HostHandle,
}

impl std::fmt::Debug for Claude {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Claude")
    }
}

/// A value of the account, when it is filled in.
fn filled(host: &HostHandle, field: &str) -> Option<String> {
    let value = host.secret(field).ok()?.reveal().trim();
    (!value.is_empty()).then(|| value.to_owned())
}

/// Pieces nobody reads, for an answer wanted whole.
struct Dropped;

#[async_trait]
impl Pieces<Piece> for Dropped {
    async fn piece(&mut self, _: Piece) -> Answer<()> {
        Ok(())
    }
}

impl Claude {
    /// The model of the account the host holds.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    fn key(&self) -> Answer<String> {
        let key = filled(&self.host, KEY_FIELD);
        let missing = || {
            ModelError::NotConfigured
                .error("no API key")
                .person(NOT_CONNECTED)
        };
        key.ok_or_else(missing)
    }

    fn default_model(&self) -> String {
        filled(&self.host, MODEL_FIELD).unwrap_or_else(|| DEFAULT_MODEL.to_owned())
    }

    fn model_for(&self, request: &ChatRequest) -> String {
        let chosen = request.model.as_deref().map(str::trim);
        let chosen = chosen.filter(|model| !model.is_empty()).map(str::to_owned);
        chosen.unwrap_or_else(|| self.default_model())
    }

    fn http(&self) -> Answer<&Arc<dyn Outbound>> {
        self.host.http()
    }

    /// The wait of a call: what is left until its deadline, within the limits of the old writing model.
    fn wait(&self, call: &Call) -> u64 {
        let left = (call.deadline - self.host.now()).whole_milliseconds();
        let left = u64::try_from(left).unwrap_or(SHORTEST_MS);
        left.clamp(SHORTEST_MS, LONGEST_MS)
    }

    fn request(&self, call: &Call, method: Method, url: Url, key: &str) -> HttpRequest {
        let options = CallOptions {
            timeout_ms: self.wait(call),
            max_bytes: LARGEST_ANSWER,
            ..CallOptions::default()
        };
        HttpRequest::new(method, url)
            .header("x-api-key", key)
            .header("anthropic-version", VERSION)
            .options(options)
    }

    async fn ask(
        &self,
        call: &Call,
        request: &ChatRequest,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        let key = self.key()?;
        let body = wire::body(request, &self.model_for(request))?;
        let asked = self
            .request(call, Method::Post, address("messages")?, &key)
            .json(&body);
        let opened = self.http()?.open(asked).await;
        let opened = opened.map_err(|error| failure::unreached(&error))?;
        if (200..300).contains(&opened.status) {
            return stream::read(opened, pieces).await;
        }
        let whole = opened.collect().await;
        let whole = whole.map_err(|error| failure::unreached(&error))?;
        Err(failure::refused(&whole))
    }

    async fn page(&self, call: &Call, key: &str, after: Option<&str>) -> Answer<ModelsPage> {
        let mut url = address("models")?;
        url.query_pairs_mut().append_pair("limit", PAGE);
        if let Some(after) = after {
            url.query_pairs_mut().append_pair("after_id", after);
        }
        let asked = self.request(call, Method::Get, url, key);
        let answer = self.http()?.send(asked).await;
        let answer = answer.map_err(|error| failure::unreached(&error))?;
        if !answer.is_success() {
            return Err(failure::refused(&answer));
        }
        let read = serde_json::from_slice(&answer.body.0);
        read.map_err(|error| failure::invalid(format!("a page of models that is no page: {error}")))
    }
}

/// An address of the interface.
fn address(path: &str) -> Answer<Url> {
    let written = format!("https://{HOST}/v1/{path}");
    Url::parse(&written).map_err(|error| CallError::halt("invalid_address", error.to_string()))
}

/// What every account of this plugin can do.
const ABILITIES: Abilities = Abilities {
    schema: SchemaSupport::Native,
    tools: true,
    streaming: true,
    images: true,
};

#[async_trait]
impl ModelChat for Claude {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        Ok(Description {
            abilities: ABILITIES,
            data: DataPolicy::Outside {
                provider: "Anthropic".to_owned(),
            },
            default_model: Some(self.default_model()),
        })
    }

    async fn complete(&self, call: &Call, request: ChatRequest) -> Answer<ChatReply> {
        self.ask(call, &request, &mut Dropped).await
    }

    async fn stream(
        &self,
        call: &Call,
        request: ChatRequest,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        self.ask(call, &request, pieces).await
    }

    async fn models(&self, call: &Call, _: Nothing) -> Answer<Vec<ModelInfo>> {
        let key = self.key()?;
        let mut listed = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MOST_PAGES {
            let page = self.page(call, &key, after.as_deref()).await?;
            let more = page.has_more;
            after.clone_from(&page.last_id);
            listed.extend(page.models());
            if !more || after.is_none() {
                break;
            }
        }
        Ok(listed)
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}
