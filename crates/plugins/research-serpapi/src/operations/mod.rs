// SPDX-License-Identifier: Apache-2.0
//! What the plugin offers, one file for each kind of research. A new one gets a line in [`offers`], [`plan`] and [`run`].

mod answers;
mod keywords;
mod news;
mod place;
mod rank;
mod sources;
mod transcript;
mod videos;

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Offer;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::suggestions;

/// The longest question or keyword of a search, in characters.
const LONGEST_SEARCH: usize = 700;

/// In the order of the old provider.
pub(crate) fn offers() -> Vec<Offer> {
    vec![
        rank::offer(),
        answers::offer(),
        suggestions::offer(),
        videos::offer(),
        news::offer(),
        transcript::offer(),
    ]
}

/// Checks the whole input and says how many searches the run will send.
pub(crate) fn plan(request: &RunRequest) -> Answer<Plan> {
    match request.operation.as_str() {
        rank::KEY => rank::plan(request),
        answers::KEY => answers::plan(request),
        suggestions::KEY => suggestions::plan(request),
        videos::KEY => videos::plan(request),
        news::KEY => news::plan(request),
        transcript::KEY => transcript::plan(request),
        other => Err(not_offered(other)),
    }
}

pub(crate) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    match request.operation.as_str() {
        rank::KEY => rank::run(host, request).await,
        answers::KEY => answers::run(host, request).await,
        suggestions::KEY => keywords::run(host, request).await,
        videos::KEY => videos::run(host, request).await,
        news::KEY => news::run(host, request).await,
        transcript::KEY => transcript::run(host, request).await,
        other => Err(not_offered(other)),
    }
}
