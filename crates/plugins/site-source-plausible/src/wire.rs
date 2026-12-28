// SPDX-License-Identifier: Apache-2.0
//! The calls to Plausible, in the form its public documentation gives, and what its answers mean.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method};
use ever_pinler_site_source_api::account_refused;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use url::Url;

use crate::{ADDRESS_FIELD, CLOUD_HOST, KEY_FIELD};

/// The longest wait for one answer.
const ANSWER_MS: u64 = 60_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 32 * 1024 * 1024;
/// How much of a refusal goes into the log.
const LOGGED: usize = 300;
/// The wait after a busy answer that does not say how long.
const BUSY_WAIT_SECONDS: u64 = 60;
/// Sites per page of the list of sites.
const SITES_PAGE: u32 = 100;

/// The sentence of a key Plausible refused.
pub const KEY_REFUSED: &str =
    "Plausible refused the saved Stats API key. Save a new key to read the visits again.";
/// The sentence of a plan without the Stats API.
pub const PLAN_REFUSED: &str = "The Plausible plan of this account does not include the Stats API.";
/// The sentence of an instance address that is no web address.
pub const BAD_ADDRESS: &str =
    "The address of the Plausible instance must start with https:// or http://.";

/// Where the account's Plausible answers, and its key.
pub(crate) struct Account {
    base: String,
    key: String,
    own: bool,
}

/// A value of the account, trimmed, when it has one.
fn filled<'a>(host: &'a HostHandle, field: &str) -> Option<&'a str> {
    let value = host.secret(field).ok()?.reveal().trim();
    (!value.is_empty()).then_some(value)
}

/// The address of an own instance without its last slash, when it is a web address.
fn instance(address: &str) -> Option<String> {
    let parsed = Url::parse(address).ok()?;
    let web = matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some();
    web.then(|| parsed.as_str().trim_end_matches('/').to_owned())
}

impl Account {
    /// The account of the handle, or why it cannot be used.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let Some(key) = filled(host, KEY_FIELD) else {
            return Err(CallError::halt(
                "no_key",
                "the account has no Stats API key",
            ));
        };
        let own = filled(host, ADDRESS_FIELD);
        let base = match own {
            None => format!("https://{CLOUD_HOST}"),
            Some(address) => instance(address).ok_or_else(|| {
                CallError::halt("invalid_address", "the instance address is no web address")
                    .person(BAD_ADDRESS)
            })?,
        };
        Ok(Self {
            base,
            key: key.to_owned(),
            own: own.is_some(),
        })
    }

    fn address(&self, path: &str) -> Answer<Url> {
        let text = format!("{}{path}", self.base);
        Url::parse(&text).map_err(|error| {
            CallError::halt("invalid_address", error.to_string()).person(BAD_ADDRESS)
        })
    }

    fn request(&self, method: Method, address: Url) -> HttpRequest {
        let options = CallOptions {
            timeout_ms: ANSWER_MS,
            max_bytes: LARGEST_ANSWER,
            private_network: self.own,
            ..CallOptions::default()
        };
        HttpRequest::new(method, address)
            .header("authorization", format!("Bearer {}", self.key))
            .header("accept", "application/json")
            .options(options)
    }

    /// The request for a page of the sites the key reads, after the cursor of the page before.
    pub(crate) fn sites(&self, after: Option<&str>) -> Answer<HttpRequest> {
        let mut address = self.address("/api/v1/sites")?;
        address
            .query_pairs_mut()
            .append_pair("limit", &SITES_PAGE.to_string());
        if let Some(after) = after {
            address.query_pairs_mut().append_pair("after", after);
        }
        Ok(self.request(Method::Get, address))
    }

    /// The request of a question to the Stats API.
    pub(crate) fn query(&self, body: &Value) -> Answer<HttpRequest> {
        let address = self.address("/api/v2/query")?;
        Ok(self.request(Method::Post, address).json(body))
    }
}

/// Sends a request and gives back the body of its answer, or what a refusal means for the caller.
pub(crate) async fn send(host: &HostHandle, request: HttpRequest) -> Answer<Vec<u8>> {
    let http = host.http()?;
    let answer = http.send(request).await.map_err(CallError::from)?;
    if answer.is_success() {
        return Ok(answer.body.0);
    }
    Err(refused(&answer))
}

/// A refusal: a key or a plan that cannot work until a person acts, a busy service, or a question it will not answer.
fn refused(answer: &HttpAnswer) -> CallError {
    let said: String = answer.text().chars().take(LOGGED).collect();
    let log = format!("Plausible answered {}: {said}", answer.status);
    match answer.status {
        401 | 403 => account_refused(KEY_REFUSED),
        402 => account_refused(PLAN_REFUSED),
        404 => CallError::permanent("unknown_property", log),
        408 | 425 | 429 | 500..=599 => {
            let wait = answer
                .header("retry-after")
                .and_then(|value| value.trim().parse().ok());
            CallError::retry("source_busy", log).wait(wait.unwrap_or(BUSY_WAIT_SECONDS))
        }
        _ => CallError::permanent("question_refused", log),
    }
}

/// An answer read as `T`.
pub(crate) fn read<T: DeserializeOwned>(body: &[u8]) -> Answer<T> {
    serde_json::from_slice(body).map_err(|error| {
        let log = format!("an answer of Plausible that cannot be read: {error}");
        CallError::permanent("unreadable_answer", log)
    })
}

/// A page of the list of sites.
#[derive(Debug, Deserialize)]
pub(crate) struct SitesPage {
    pub(crate) sites: Vec<Site>,
    #[serde(default)]
    pub(crate) meta: SitesMeta,
}

/// A site of the list.
#[derive(Debug, Deserialize)]
pub(crate) struct Site {
    pub(crate) domain: String,
}

/// Where the list goes on.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct SitesMeta {
    #[serde(default)]
    pub(crate) after: Option<String>,
}

/// The answer of the Stats API.
#[derive(Debug, Deserialize)]
pub(crate) struct QueryAnswer {
    pub(crate) results: Vec<QueryRow>,
}

/// One row: the values of the dimensions and of the metrics, in the order asked.
#[derive(Debug, Deserialize)]
pub(crate) struct QueryRow {
    #[serde(default)]
    pub(crate) metrics: Vec<Value>,
    #[serde(default)]
    pub(crate) dimensions: Vec<Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_own_instance_is_a_web_address_kept_with_its_path() {
        assert_eq!(
            instance("https://stats.example.com/"),
            Some("https://stats.example.com".to_owned())
        );
        assert_eq!(
            instance("http://10.0.0.5:8000/plausible/"),
            Some("http://10.0.0.5:8000/plausible".to_owned())
        );
        assert_eq!(instance("stats.example.com"), None);
        assert_eq!(instance("ftp://stats.example.com"), None);
    }
}
