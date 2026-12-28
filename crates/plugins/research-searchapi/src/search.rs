// SPDX-License-Identifier: Apache-2.0
//! The calls to the supplier. A search is sent once: it is paid for when it arrives.

use std::sync::Arc;

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Method, Outbound};
use ever_pinler_supplier_evidence::values::{is_set, object, text};
use ever_pinler_supplier_evidence::{
    KEY_CHECK_TIMEOUT_MS, TIMEOUT_MS, is_moment, json_object, names_an_error,
};
use ever_pinler_text_rules::characters::trim;
use serde_json::{Map, Value};
use url::{ParseError, Url};

use crate::KEY_FIELD;

const SUPPLIER: &str = "SearchApi";
const SEARCH: &str = "https://www.searchapi.io/api/v1/search";
/// How many searches an account made in a day. The supplier says that it is free of charge.
const STATISTICS: &str = "https://www.searchapi.io/api/v1/search_analytics?time_period=last_day";

/// The parameters of a search.
pub(crate) type Parameters = Vec<(&'static str, String)>;

/// The supplier with the account of one workspace.
pub(crate) struct Supplier {
    http: Arc<dyn Outbound>,
    /// The header with the key.
    authorization: String,
}

impl Supplier {
    pub(crate) fn new(host: &HostHandle) -> Answer<Self> {
        let key = host.secret(KEY_FIELD)?.reveal();
        Ok(Self {
            http: Arc::clone(host.http()?),
            authorization: format!("Bearer {key}"),
        })
    }

    /// Sends a search.
    pub(crate) async fn search(&self, parameters: &Parameters) -> Answer<Found> {
        let request = HttpRequest::get(address(parameters)?);
        self.object(request, TIMEOUT_MS).await.map(Found)
    }

    /// Asks a question that costs nothing. `body` is what is asked, about `parameters`.
    pub(crate) async fn ask(
        &self,
        parameters: &Parameters,
        body: &Value,
        timeout_ms: u64,
    ) -> Answer<Map<String, Value>> {
        let request = HttpRequest::new(Method::Post, address(parameters)?).json(body);
        self.object(request, timeout_ms).await
    }

    /// Asks for the statistics of the account, which costs no search. Only a key the supplier knows gets an answer.
    pub(crate) async fn statistics(&self) -> Answer<Map<String, Value>> {
        let request = HttpRequest::get(parsed(Url::parse(STATISTICS))?);
        self.object(request, KEY_CHECK_TIMEOUT_MS).await
    }

    async fn object(&self, request: HttpRequest, timeout_ms: u64) -> Answer<Map<String, Value>> {
        let request = request.header("authorization", self.authorization.as_str());
        json_object(self.http.as_ref(), SUPPLIER, request, timeout_ms).await
    }
}

fn address(parameters: &Parameters) -> Answer<Url> {
    parsed(Url::parse_with_params(SEARCH, parameters))
}

fn parsed(url: Result<Url, ParseError>) -> Answer<Url> {
    url.map_err(|error| CallError::permanent("invalid_address", error.to_string()))
}

/// What the supplier answered to a search.
pub(crate) struct Found(pub(crate) Map<String, Value>);

impl Found {
    fn metadata(&self) -> &Map<String, Value> {
        object(self.0.get("search_metadata"))
    }

    /// A member of the answer.
    pub(crate) fn get(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    /// The name of the search, as the supplier wrote it.
    pub(crate) fn name(&self) -> &str {
        text(self.metadata().get("id"))
    }

    /// The same without the spaces around it, or nothing.
    pub(crate) fn search_id(&self) -> Option<&str> {
        Some(trim(self.name())).filter(|id| !id.is_empty())
    }

    /// When the search was made.
    pub(crate) fn observed_at(&self) -> Option<&str> {
        let created = text(self.metadata().get("created_at"));
        is_moment(created).then_some(created)
    }

    /// Whether the supplier says that it finished the search.
    pub(crate) fn is_finished(&self) -> bool {
        text(self.metadata().get("status")).eq_ignore_ascii_case("success")
    }

    /// Whether the supplier says anything as an error.
    pub(crate) fn has_error(&self) -> bool {
        is_set(self.0.get("error"))
    }

    /// Whether the supplier finished the search and names nothing that went wrong. It may have found nothing.
    pub(crate) fn is_complete(&self) -> bool {
        self.is_finished() && !names_an_error(&self.0)
    }
}

/// A search the supplier could not finish.
pub(crate) fn not_finished() -> CallError {
    let log = "SearchApi could not complete the request. Check the connection and quota.";
    CallError::permanent("search_failed", log)
}
