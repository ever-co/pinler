// SPDX-License-Identifier: Apache-2.0
//! What the plugin offers, one file for each kind of research. A new one gets a line in [`offers`], [`plan`] and [`run`].

mod answers;
mod assistants;
mod grid;
mod keywords;
mod rank;

use ever_pinler_core::contract::Answer;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Offer;
use ever_pinler_plugin_api::plugin::not_offered;
use ever_pinler_research_provider_api::{Plan, RunRequest, RunResult};
use ever_pinler_supplier_evidence::{is_country, suggestions};

use crate::search::Supplier;

/// The longest question or keyword of a search, in characters.
const LONGEST_SEARCH: usize = 700;

/// In the order of the old provider.
pub(crate) fn offers() -> Vec<Offer> {
    vec![
        rank::offer(),
        answers::offer(),
        grid::offer(),
        suggestions::offer(),
    ]
}

/// Checks the whole input and says how many searches the run will send.
pub(crate) fn plan(request: &RunRequest) -> Answer<Plan> {
    match request.operation.as_str() {
        rank::KEY => rank::plan(request),
        answers::KEY => answers::plan(request),
        grid::KEY => grid::plan(request),
        suggestions::KEY => suggestions::plan(request),
        other => Err(not_offered(other)),
    }
}

pub(crate) async fn run(host: &HostHandle, request: &RunRequest) -> Answer<RunResult> {
    let supplier = Supplier::new(host)?;
    match request.operation.as_str() {
        rank::KEY => rank::run(&supplier, request).await,
        answers::KEY => answers::run(&supplier, request).await,
        grid::KEY => grid::run(&supplier, request).await,
        suggestions::KEY => keywords::run(&supplier, request).await,
        other => Err(not_offered(other)),
    }
}

/// Where a search is made. A market that is no code of a country, such as `Madrid`, is sent as the name of a place.
fn place(market: &str) -> (&'static str, String) {
    if is_country(market) {
        ("gl", market.to_ascii_lowercase())
    } else {
        ("location", market.to_owned())
    }
}
