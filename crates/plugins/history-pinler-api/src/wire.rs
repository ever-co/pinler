// SPDX-License-Identifier: Apache-2.0
//! The calls to the public API of the live app with a read-only integration key, and what its answers mean.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpAnswer, HttpRequest, Method};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use url::Url;

use crate::{ADDRESS_FIELD, API_HOST, KEY_FIELD};

/// The longest wait for one answer.
const ANSWER_MS: u64 = 60_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 32 * 1024 * 1024;
/// How much of a refusal goes into the log.
const LOGGED: usize = 300;
/// The wait after a busy answer that does not say how long.
const BUSY_WAIT_SECONDS: u64 = 60;

/// The sentence of a key the live app refused.
pub const KEY_REFUSED: &str = "Pinler refused the saved integration key. Save a new read-only key to import the answers again.";
/// The sentence of an address that is no web address.
pub const BAD_ADDRESS: &str = "The address of the Pinler API must start with https:// or http://.";

/// Where the account's live app answers, and its key.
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

/// The address without its last slash, when it is a web address.
fn web_address(address: &str) -> Option<String> {
    let parsed = Url::parse(address).ok()?;
    let web = matches!(parsed.scheme(), "http" | "https") && parsed.host_str().is_some();
    web.then(|| parsed.as_str().trim_end_matches('/').to_owned())
}

/// Whether a project id of the live app is a plain id, so it can stand in a path.
pub(crate) fn project_id(project: &str) -> bool {
    let parts: Vec<usize> = project.split('-').map(str::len).collect();
    let hex = project
        .chars()
        .all(|one| one == '-' || one.is_ascii_hexdigit());
    hex && parts == [8, 4, 4, 4, 12]
}

impl Account {
    /// The account of the handle, or why it cannot be used.
    pub(crate) fn of(host: &HostHandle) -> Answer<Self> {
        let Some(key) = filled(host, KEY_FIELD) else {
            return Err(CallError::halt(
                "no_key",
                "the account has no integration key",
            ));
        };
        let own = filled(host, ADDRESS_FIELD);
        let base = match own {
            None => format!("https://{API_HOST}"),
            Some(address) => web_address(address).ok_or_else(|| {
                CallError::halt("invalid_address", "the API address is no web address")
                    .person(BAD_ADDRESS)
            })?,
        };
        Ok(Self {
            base,
            key: key.to_owned(),
            own: own.is_some(),
        })
    }

    /// The request for the runs of a project, newest first, from a place in that list.
    pub(crate) fn runs(&self, project: &str, offset: u64, limit: u64) -> Answer<HttpRequest> {
        let text = format!("{}/v1/projects/{project}/runs", self.base);
        let mut address = Url::parse(&text).map_err(|error| {
            CallError::halt("invalid_address", error.to_string()).person(BAD_ADDRESS)
        })?;
        address
            .query_pairs_mut()
            .append_pair("limit", &limit.to_string())
            .append_pair("offset", &offset.to_string());
        let options = CallOptions {
            timeout_ms: ANSWER_MS,
            max_bytes: LARGEST_ANSWER,
            private_network: self.own,
            ..CallOptions::default()
        };
        Ok(HttpRequest::new(Method::Get, address)
            .header("authorization", format!("Bearer {}", self.key))
            .header("accept", "application/json")
            .options(options))
    }
}

/// What the live app answered for a list of runs: the runs, or nothing for a project it does not know.
pub(crate) enum Listed {
    Runs(Vec<Run>),
    UnknownProject,
}

/// Sends a request for runs and reads its answer.
pub(crate) async fn send(host: &HostHandle, request: HttpRequest) -> Answer<Listed> {
    let http = host.http()?;
    let answer = http.send(request).await.map_err(CallError::from)?;
    if answer.status == 404 {
        return Ok(Listed::UnknownProject);
    }
    if !answer.is_success() {
        return Err(refused(&answer));
    }
    read(&answer.body.0).map(Listed::Runs)
}

/// A refusal: a key that cannot work until a person acts, a busy service, or a question it will not answer.
fn refused(answer: &HttpAnswer) -> CallError {
    let said: String = answer.text().chars().take(LOGGED).collect();
    let log = format!("Pinler answered {}: {said}", answer.status);
    match answer.status {
        401 | 403 => CallError::halt("key_refused", log).person(KEY_REFUSED),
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
fn read<T: DeserializeOwned>(body: &[u8]) -> Answer<T> {
    serde_json::from_slice(body).map_err(|error| {
        let log = format!("an answer of Pinler that cannot be read: {error}");
        CallError::permanent("unreadable_answer", log)
    })
}

/// A run of the live app, as `listRuns` gives it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Run {
    pub(crate) id: String,
    pub(crate) status: String,
    #[serde(default)]
    pub(crate) observations: Vec<Observation>,
    #[serde(with = "time::serde::rfc3339")]
    pub(crate) created_at: OffsetDateTime,
    #[serde(default, with = "time::serde::rfc3339::option")]
    pub(crate) completed_at: Option<OffsetDateTime>,
}

/// One observation of a run.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Observation {
    pub(crate) kind: String,
    #[serde(default)]
    pub(crate) label: Option<String>,
    #[serde(default)]
    pub(crate) value: Value,
    #[serde(default)]
    pub(crate) url: Option<String>,
    #[serde(default)]
    pub(crate) details: Map<String, Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_id_is_a_plain_id_and_an_address_a_web_address() {
        assert!(project_id("6f1c2b0a-1d2e-4f3a-9b8c-7d6e5f4a3b2c"));
        assert!(!project_id("salon-project"));
        assert!(!project_id("6f1c2b0a-1d2e-4f3a-9b8c-7d6e5f4a3b2c/../x"));
        assert_eq!(
            web_address("https://api.example.com/"),
            Some("https://api.example.com".to_owned())
        );
        assert_eq!(web_address("api.example.com"), None);
    }
}
