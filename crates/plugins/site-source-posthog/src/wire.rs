// SPDX-License-Identifier: Apache-2.0
//! The calls to PostHog, in the form its public documentation gives, and what its answers mean.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method};
use ever_pinler_site_source_api::account_refused;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use crate::{ADDRESS_FIELD, EU_CLOUD_HOST, KEY_FIELD, US_CLOUD_HOST};

/// The longest wait for one answer; a query runs for 10 seconds at most, and may wait its turn for 30.
const ANSWER_MS: u64 = 90_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 64 * 1024 * 1024;
/// How much of a refusal goes into the log.
const LOGGED: usize = 300;
/// The wait after a busy answer that does not say how long.
const BUSY_WAIT_SECONDS: u64 = 60;
/// Projects per page of the list of projects.
const PROJECTS_PAGE: u32 = 100;

/// The sentence of a key PostHog refused.
pub const KEY_REFUSED: &str =
    "PostHog refused the saved personal API key. Save a new key to read the visits again.";
/// The sentence of a key that may not read projects or run queries.
pub const SCOPE_REFUSED: &str = "The saved personal API key of PostHog may not read projects or run queries. Give it both, then save it again.";
/// The sentence of an address that is no web address.
pub const BAD_ADDRESS: &str = "The address of PostHog must start with https:// or http://.";

/// Where the account's PostHog answers, and its key.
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

/// The address of PostHog without its last slash, with whether it is an instance of the customer's own, when it is a
/// web address.
fn address_of(address: &str) -> Option<(String, bool)> {
    let parsed = Url::parse(address).ok()?;
    let host = parsed.host_str()?;
    let web = matches!(parsed.scheme(), "http" | "https");
    let own = host != US_CLOUD_HOST && host != EU_CLOUD_HOST;
    web.then(|| (parsed.as_str().trim_end_matches('/').to_owned(), own))
}

impl Account {
    /// The account of the handle, or why it cannot be used.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let Some(key) = filled(host, KEY_FIELD) else {
            return Err(CallError::halt(
                "no_key",
                "the account has no personal API key",
            ));
        };
        let (base, own) = match filled(host, ADDRESS_FIELD) {
            None => (format!("https://{US_CLOUD_HOST}"), false),
            Some(address) => address_of(address).ok_or_else(|| {
                CallError::halt("invalid_address", "the address is no web address")
                    .person(BAD_ADDRESS)
            })?,
        };
        Ok(Self {
            base,
            key: key.to_owned(),
            own,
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

    /// The request for the first page of the projects the key reads.
    pub(crate) fn projects(&self) -> Answer<HttpRequest> {
        let mut address = self.address("/api/projects/")?;
        address
            .query_pairs_mut()
            .append_pair("limit", &PROJECTS_PAGE.to_string());
        Ok(self.request(Method::Get, address))
    }

    /// The request for the page PostHog named as the next one, when it is an address of the same PostHog.
    pub(crate) fn next_projects(&self, next: &str) -> Option<HttpRequest> {
        let same = next.starts_with(&format!("{}/", self.base));
        let address = Url::parse(next).ok().filter(|_| same)?;
        Some(self.request(Method::Get, address))
    }

    /// The request of a query of a project, written in PostHog's own SQL.
    pub(crate) fn query(&self, project: u64, sql: &str) -> Answer<HttpRequest> {
        let address = self.address(&format!("/api/projects/{project}/query/"))?;
        let body = json!({ "query": { "kind": "HogQLQuery", "query": sql } });
        Ok(self.request(Method::Post, address).json(&body))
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

/// A refusal: a key that cannot work until a person acts, a busy service, or a question it will not answer.
fn refused(answer: &HttpAnswer) -> CallError {
    let said: String = answer.text().chars().take(LOGGED).collect();
    let log = format!("PostHog answered {}: {said}", answer.status);
    match answer.status {
        401 => account_refused(KEY_REFUSED),
        403 => account_refused(SCOPE_REFUSED),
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
        let log = format!("an answer of PostHog that cannot be read: {error}");
        CallError::permanent("unreadable_answer", log)
    })
}

/// A page of the list of projects.
#[derive(Debug, Deserialize)]
pub(crate) struct ProjectsPage {
    pub(crate) results: Vec<Project>,
    #[serde(default)]
    pub(crate) next: Option<String>,
}

/// A project of the list.
#[derive(Debug, Deserialize)]
pub(crate) struct Project {
    pub(crate) id: u64,
    pub(crate) name: String,
}

/// The answer of a query: its rows, each with the values of the columns in the order asked.
#[derive(Debug, Deserialize)]
pub(crate) struct QueryAnswer {
    pub(crate) results: Vec<Vec<Value>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_a_cloud_or_an_own_instance() {
        let eu = address_of("https://eu.posthog.com/");
        assert_eq!(eu, Some(("https://eu.posthog.com".to_owned(), false)));
        let own = address_of("http://10.0.0.7:8000/");
        assert_eq!(own, Some(("http://10.0.0.7:8000".to_owned(), true)));
        assert_eq!(address_of("eu.posthog.com"), None);
        assert_eq!(address_of("ftp://posthog.example.com"), None);
    }
}
