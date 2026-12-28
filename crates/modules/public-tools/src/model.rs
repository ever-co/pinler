// SPDX-License-Identifier: Apache-2.0
//! The writing model of the operator: any server with the common `/chat/completions` interface. It belongs to the
//! installation and to no workspace, so it is called at the address of the settings and through no account.

use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::outbound::{
    AllowedHost, CallOptions, HttpRequest, Method, Outbound, OutboundError, Redirects,
};
use serde_json::{Value, json};
use url::Url;

use crate::settings;

const LONGEST_NAME: usize = 200;
const TIMEOUT_MS: u64 = 30_000;
const TEMPERATURE: f64 = 0.7;
const MOST_TOKENS: u32 = 700;
/// 700 tokens need a few kilobytes.
const LARGEST_ANSWER: u64 = 1024 * 1024;
const THIS_COMPUTER: [&str; 3] = ["127.0.0.1", "[::1]", "localhost"];

/// A model that is set up.
#[derive(Debug, Clone)]
pub(crate) struct Model {
    address: Url,
    name: String,
    key: Option<Secret>,
}

/// Why a model gave no text. It is for the log: the caller reads one sentence for all of them.
#[derive(Debug, thiserror::Error)]
pub(crate) enum NoText {
    #[error("{}", .0.log)]
    NoAnswer(OutboundError),
    #[error("The model returned HTTP {0}.")]
    Status(u16),
    #[error("The model returned no text.")]
    Nothing,
}

impl Model {
    /// The model of the settings. None: it is not set up, or in a way that would show its key or the texts to others.
    pub(crate) fn of(env: &DeclaredEnv) -> Option<Self> {
        let base = env.get(settings::MODEL_ADDRESS)?;
        let name = env.get(settings::MODEL)?;
        if name.encode_utf16().count() > LONGEST_NAME {
            return None;
        }
        let address = format!("{}/chat/completions", base.trim_end_matches('/'));
        let address = Url::parse(&address).ok()?;
        let is_here = address
            .host_str()
            .is_some_and(|host| THIS_COMPUTER.contains(&host));
        let is_private = address.scheme() == "https" || (is_here && address.scheme() == "http");
        let has_password = !address.username().is_empty() || address.password().is_some();
        (is_private && !has_password).then(|| Self {
            address,
            name: name.to_owned(),
            key: env.secret(settings::MODEL_KEY).cloned(),
        })
    }

    /// What the model answers to `user` under the instructions `system`.
    pub(crate) async fn ask(
        &self,
        outbound: &dyn Outbound,
        system: &str,
        user: &str,
    ) -> Result<String, NoText> {
        let answer = outbound.send(self.request(system, user)).await;
        let answer = answer.map_err(NoText::NoAnswer)?;
        if !(200..300).contains(&answer.status) {
            return Err(NoText::Status(answer.status));
        }
        // Servers put different things beside the first choice, so only its text is looked at.
        let answer: Value = serde_json::from_slice(&answer.body.0).unwrap_or_default();
        let said = answer.pointer("/choices/0/message/content");
        let text = said.and_then(Value::as_str);
        let text = text.filter(|text| !text.trim().is_empty());
        text.map(str::to_owned).ok_or(NoText::Nothing)
    }

    fn request(&self, system: &str, user: &str) -> HttpRequest {
        let mut request = HttpRequest::new(Method::Post, self.address.clone())
            .json(&self.question(system, user))
            .options(self.options());
        if let Some(key) = &self.key {
            request = request.header("authorization", format!("Bearer {}", key.reveal()));
        }
        request
    }

    fn question(&self, system: &str, user: &str) -> Value {
        json!({
            "model": self.name,
            "temperature": TEMPERATURE,
            "max_tokens": MOST_TOKENS,
            "messages": [
                { "role": "system", "content": system },
                { "role": "user", "content": user },
            ],
        })
    }

    /// Only the host the operator named is called, wherever it is. A redirect is no answer: it would take the key along.
    fn options(&self) -> CallOptions {
        let host = AllowedHost {
            name: self.address.host_str().unwrap_or_default().to_owned(),
            below: false,
            by_operator: true,
        };
        CallOptions {
            timeout_ms: TIMEOUT_MS,
            max_bytes: LARGEST_ANSWER,
            redirects: Redirects::Return,
            private_network: true,
            allowed_hosts: Some(vec![host]),
            ..CallOptions::default()
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
