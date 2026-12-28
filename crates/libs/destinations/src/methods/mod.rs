// SPDX-License-Identifier: Apache-2.0
//! The three ways in Pinler knows, as `destination.method@1`: a pull request or an issue on GitHub, the official
//! registry of servers, and a form on a site. The plugins `destination-github`, `destination-mcp-registry` and
//! `destination-web-form` offer them. The code is here because the way by hand must work without the plugin too: an
//! entry is then still placed, handed over and looked after, and only the sending is gone.

mod form;
mod github;
mod registry;

use std::sync::Arc;

use ever_pinler_core::contract::CallError;
use ever_pinler_destination_api::{DestinationMethod, Method, PreparedChange, Receipt};

pub use form::FormMethod;
pub use github::GithubMethod;
pub use registry::{REGISTRY_URL, RegistryMethod};

/// A receipt that names neither a thread nor a listing.
pub const NOT_FOLLOWED: &str = "Pinler follows pull requests, issues and listing pages. Record the listing page once the destination shows it.";
const NO_LISTING: &str = "This submission names no listing to check.";

/// The method Pinler knows a way in by, or nothing for a destination that takes no entries. `registry` is the address of
/// the registry of servers.
#[must_use]
pub fn known(method: Method, registry: &str) -> Option<Arc<dyn DestinationMethod>> {
    match method {
        Method::GithubPullRequest | Method::GithubIssue => Some(Arc::new(GithubMethod)),
        Method::RegistryApi => Some(Arc::new(RegistryMethod::at(registry))),
        Method::WebForm | Method::AgentApi => Some(Arc::new(FormMethod)),
        Method::None => None,
    }
}

/// The way in that looks after a sent entry. It follows what was sent: a thread is on GitHub, and a listing is in the
/// registry or on a page.
#[must_use]
pub fn follows(change: &PreparedChange, receipt: &Receipt) -> Method {
    match receipt.kind.as_str() {
        "pull-request" => Method::GithubPullRequest,
        "issue" => Method::GithubIssue,
        _ if change.registry.is_some() => Method::RegistryApi,
        _ => Method::WebForm,
    }
}

/// The refusal of a way in that goes out by hand.
fn by_hand(sentence: &str) -> CallError {
    CallError::permanent("not_sent", "this way in goes out by hand").person(sentence)
}
