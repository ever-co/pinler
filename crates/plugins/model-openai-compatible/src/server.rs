// SPDX-License-Identifier: Apache-2.0
//! The model of one account. Every answer is streamed, so a long one never reaches the limit of a request; `complete`
//! reads the same stream and keeps only its end.

use std::net::IpAddr;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing, Pieces};
use ever_pinler_model_api::{
    Abilities, ChatReply, ChatRequest, DataPolicy, Description, ModelChat, ModelInfo, Piece,
    SchemaSupport,
};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Method, Outbound};
use url::{Host, Url};

use crate::wire::ModelList;
use crate::{ADDRESS_FIELD, KEY_FIELD, MODEL_FIELD, failure, stream, wire};

/// The longest wait for an answer: a model on a small computer can write slowly.
const LONGEST_MS: u64 = 10 * 60_000;
/// The shortest wait a call is given, even near its deadline.
const SHORTEST_MS: u64 = 1_000;
/// The largest answer read.
const LARGEST_ANSWER: u64 = 16 * 1024 * 1024;

/// What every account of this plugin can do. Whether the model of an account reads pictures or calls tools is its own;
/// a server that cannot refuses the request, and the caller hears it as refused.
const ABILITIES: Abilities = Abilities {
    schema: SchemaSupport::PlainJson,
    tools: true,
    streaming: true,
    images: true,
};

/// A model behind the chat interface, through one account.
pub struct Server {
    host: HostHandle,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Server")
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

/// Whether the address is on this computer.
fn is_this_computer(address: &Url) -> bool {
    match address.host() {
        Some(Host::Domain(name)) => {
            let name = name.to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost")
        }
        Some(Host::Ipv4(ip)) => IpAddr::V4(ip).is_loopback(),
        Some(Host::Ipv6(ip)) => IpAddr::V6(ip).is_loopback(),
        None => false,
    }
}

impl Server {
    /// The model of the account the host holds.
    #[must_use]
    pub const fn new(host: HostHandle) -> Self {
        Self { host }
    }

    /// The address of the server, ending in a slash so the paths of the interface follow it.
    fn address(&self) -> Answer<Url> {
        let Some(written) = filled(&self.host, ADDRESS_FIELD) else {
            return Err(failure::no_address("no address"));
        };
        let with_slash = format!("{}/", written.trim_end_matches('/'));
        let parsed = Url::parse(&with_slash);
        let address = parsed.map_err(|error| failure::no_address(error.to_string()))?;
        match address.scheme() {
            "https" => Ok(address),
            "http" if is_this_computer(&address) => Ok(address),
            "http" => Err(failure::not_secure("plain http outside this computer")),
            other => Err(failure::no_address(format!("the scheme {other}"))),
        }
    }

    fn at(&self, path: &str) -> Answer<Url> {
        let joined = self.address()?.join(path);
        joined.map_err(|error| failure::no_address(error.to_string()))
    }

    fn model_for(&self, request: &ChatRequest) -> Answer<String> {
        let chosen = request.model.as_deref().map(str::trim);
        let chosen = chosen.filter(|model| !model.is_empty()).map(str::to_owned);
        let model = chosen.or_else(|| filled(&self.host, MODEL_FIELD));
        model.ok_or_else(|| failure::rejected("no model named"))
    }

    fn http(&self) -> Answer<&Arc<dyn Outbound>> {
        self.host.http()
    }

    /// The wait of a call: what is left until its deadline, within limits.
    fn wait(&self, call: &Call) -> u64 {
        let left = (call.deadline - self.host.now()).whole_milliseconds();
        let left = u64::try_from(left).unwrap_or(SHORTEST_MS);
        left.clamp(SHORTEST_MS, LONGEST_MS)
    }

    fn request(&self, call: &Call, method: Method, url: Url) -> HttpRequest {
        let options = CallOptions {
            timeout_ms: self.wait(call),
            max_bytes: LARGEST_ANSWER,
            private_network: true,
            ..CallOptions::default()
        };
        let request = HttpRequest::new(method, url).options(options);
        match filled(&self.host, KEY_FIELD) {
            Some(key) => request.header("authorization", format!("Bearer {key}")),
            None => request,
        }
    }

    async fn ask(
        &self,
        call: &Call,
        request: &ChatRequest,
        pieces: &mut dyn Pieces<Piece>,
    ) -> Answer<ChatReply> {
        let body = wire::body(request, &self.model_for(request)?)?;
        let address = self.at("chat/completions")?;
        let asked = self.request(call, Method::Post, address).json(&body);
        let opened = self.http()?.open(asked).await;
        let opened = opened.map_err(|error| failure::unreached(&error))?;
        if (200..300).contains(&opened.status) {
            return stream::read(opened, pieces).await;
        }
        let whole = opened.collect().await;
        let whole = whole.map_err(|error| failure::unreached(&error))?;
        Err(failure::refused(&whole))
    }

    fn data(&self) -> DataPolicy {
        let Ok(address) = self.address() else {
            let provider = filled(&self.host, ADDRESS_FIELD).unwrap_or_default();
            return DataPolicy::Outside { provider };
        };
        if is_this_computer(&address) {
            return DataPolicy::ThisComputer;
        }
        let provider = address.host_str().unwrap_or_default().to_owned();
        DataPolicy::Outside { provider }
    }
}

#[async_trait]
impl ModelChat for Server {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<Description> {
        Ok(Description {
            abilities: ABILITIES,
            data: self.data(),
            default_model: filled(&self.host, MODEL_FIELD),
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
        let asked = self.request(call, Method::Get, self.at("models")?);
        let answer = self.http()?.send(asked).await;
        let answer = answer.map_err(|error| failure::unreached(&error))?;
        if !answer.is_success() {
            return Err(failure::refused(&answer));
        }
        let read: Result<ModelList, _> = serde_json::from_slice(&answer.body.0);
        let list = read.map_err(|error| {
            failure::invalid(format!("a list of models that is no list: {error}"))
        })?;
        Ok(list.models())
    }

    async fn configured(&self, _: &Call, _: Nothing) -> Answer<bool> {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_address_of_this_computer_keeps_the_text_here() {
        let here = [
            "http://localhost:11434/v1/",
            "http://127.0.0.1:1234/v1/",
            "http://[::1]:8080/v1/",
            "http://models.localhost/v1/",
        ];
        for address in here {
            let address = Url::parse(address).expect("an address");
            assert!(is_this_computer(&address), "{address}");
        }
        let away = [
            "https://models.example.com/v1/",
            "http://192.168.1.20:11434/v1/",
        ];
        for address in away {
            let address = Url::parse(address).expect("an address");
            assert!(!is_this_computer(&address), "{address}");
        }
    }
}
