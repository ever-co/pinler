// SPDX-License-Identifier: Apache-2.0
//! What sets the services apart, one file for each.

pub(crate) mod brave;
pub(crate) mod exa;
pub(crate) mod grok;
pub(crate) mod you;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method};
use ever_pinler_research_provider_api::Project;
use ever_pinler_supplier_evidence::values::{object, text};
use ever_pinler_supplier_evidence::{Citation, Details, SourcePassages, TIMEOUT_MS, json_object};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Number, Value};
use url::Url;

use crate::KEY_FIELD;

/// What is asked.
pub(crate) struct Question<'a> {
    pub(crate) prompt: &'a str,
    pub(crate) project: &'a Project,
}

/// What a service answered.
#[derive(Debug, Default)]
pub(crate) struct Read {
    pub(crate) answer: String,
    /// Nothing means that it sent no list of sources.
    pub(crate) citations: Option<Vec<Citation>>,
    pub(crate) passages: SourcePassages,
    /// Whether some of the sources or their places are missing.
    pub(crate) is_incomplete: bool,
    /// Whether the service says that it stopped before the end.
    pub(crate) is_truncated: bool,
    /// The model that answered, as the service says.
    pub(crate) model: Option<String>,
    pub(crate) requested_model: Option<String>,
    /// For which place and in which language it answered.
    pub(crate) locale: Details,
    /// In US dollars, as the service wrote it.
    pub(crate) cost: Option<Number>,
}

/// Where a service takes its key.
enum KeyHeader {
    /// `authorization: Bearer …`
    Bearer,
    /// `x-api-key: …`
    Named,
}

/// The request with a question, and with the key of the account.
fn request(
    host: &HostHandle,
    address: &str,
    header: &KeyHeader,
    body: &Value,
) -> Answer<HttpRequest> {
    let key = host.secret(KEY_FIELD)?.reveal();
    let url = Url::parse(address)
        .map_err(|error| CallError::permanent("invalid_address", error.to_string()))?;
    let request = HttpRequest::new(Method::Post, url).json(body);
    Ok(match header {
        KeyHeader::Bearer => request.header("authorization", format!("Bearer {key}")),
        KeyHeader::Named => request.header("x-api-key", key),
    })
}

/// The object a service answers in one piece.
async fn asked(
    host: &HostHandle,
    service: &str,
    request: HttpRequest,
) -> Answer<Map<String, Value>> {
    json_object(host.http()?.as_ref(), service, request, TIMEOUT_MS).await
}

/// A source whose words are its `snippet`.
fn source(given: &Value) -> Citation {
    let given = object(Some(given));
    citation(given, given.get("snippet"))
}

fn citation(given: &Map<String, Value>, excerpt: Option<&Value>) -> Citation {
    let known = |value: Option<&Value>| value.and_then(Value::as_str).map(str::to_owned);
    Citation {
        url: known(given.get("url")),
        title: known(given.get("title")),
        excerpt: known(excerpt),
        ..Citation::default()
    }
}

/// A text without the spaces around it, when there is one.
fn named(value: Option<&Value>) -> Option<String> {
    let named = trim(text(value));
    (!named.is_empty()).then(|| named.to_owned())
}
