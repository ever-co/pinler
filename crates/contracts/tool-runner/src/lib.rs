// SPDX-License-Identifier: Apache-2.0
//! The seam that runs a described tool, `tool.runner@1`.
//!
//! The request carries the files of the service and of the tool, from the catalog or from a workspace's own files, so a
//! runner needs no catalog of its own. [`ToolRunner::price`] works out the most one call can cost and calls nobody;
//! [`ToolRunner::run`] makes the call; [`ToolRunner::poll`] asks about long work a run started.
//!
//! A result, nothing found and a failure are three different answers. A failure is an error with one of the codes below,
//! and a run never answers [`Failure::Retry`](ever_pinler_core::contract::Failure::Retry): whether a refused call may be
//! made again is for the caller to decide, which knows that such a call cost nothing.

#[cfg(feature = "testing")]
pub mod testing;

use std::collections::BTreeMap;
use std::fmt;

use ever_pinler_catalog_api::{Cost, Job, Place, Provider, Rates, Tool};
use ever_pinler_core::contract;
use ever_pinler_core::secret::Secret;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The service refused the key: it is wrong, revoked or lacks a right. Nothing with this connection works until a
/// person mends it.
pub const KEY_REFUSED: &str = "key_refused";
/// The account has no credit left.
pub const OUT_OF_CREDIT: &str = "out_of_credit";
/// Too many requests: the error says how long to wait. Nothing was done and nothing was charged.
pub const TOO_MANY_REQUESTS: &str = "too_many_requests";
/// The service is busy or down for a while: the error may say how long to wait. Nothing was done and nothing was charged.
pub const BUSY: &str = "busy";
/// No connection to the service was made at all, so nothing was asked and nothing was charged. It may be asked again.
pub const NOT_REACHED: &str = "not_reached";
/// The service refused this input. Another try with the same input fails the same way.
pub const INPUT_REFUSED: &str = "input_refused";
/// The call was not made: the files or the input do not give a call this runner may send.
pub const REFUSED: &str = "refused";
/// The answer is not what the file of the tool describes. The service answered, so it may have done the work and counted
/// it: the outcome is as unknown as after a lost answer.
pub const BROKEN_ANSWER: &str = "broken_answer";
/// The service says that it failed in another way.
pub const PROVIDER_FAILED: &str = "provider_failed";
/// The service says that the long work failed. It is the one failure of a question about work that ends the work; after
/// any other one the work may still go on.
pub const WORK_FAILED: &str = "work_failed";

/// One call of a tool.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RunRequest {
    /// The file of the service.
    pub provider: Provider,
    /// The file of the tool.
    pub tool: Tool,
    /// The job it does, whose required output tells a result from nothing found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Job>,
    /// The input, as the tool's schema describes it.
    pub input: Map<String, Value>,
    /// The fields of the connection that are not secret, such as a region.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub open: Map<String, Value>,
    /// The keys of the workspace's own connection to this service. A request turned into JSON leaves them out, so a
    /// runner in another process gets none.
    #[serde(skip)]
    #[schemars(skip)]
    pub keys: Keys,
    /// The page.
    #[serde(default)]
    pub place: Place,
    /// Whether the answer keeps what the service sent as well, which only the workspace's own key may see.
    #[serde(default)]
    pub keep_raw: bool,
    /// The rates of the day, for a price in another currency than US dollars. Without its rate such a price has no
    /// amount in dollars.
    #[serde(default)]
    pub rates: Rates,
}

/// The keys a workspace connected a service with, by the id of their field. They cannot be printed: only their names show.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Keys(BTreeMap<String, Secret>);

impl Keys {
    /// One more, under the id of its field.
    #[must_use]
    pub fn with(mut self, field: impl Into<String>, key: Secret) -> Self {
        self.0.insert(field.into(), key);
        self
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The key of a field.
    #[must_use]
    pub fn get(&self, field: &str) -> Option<&Secret> {
        self.0.get(field)
    }

    /// Each key with the id of its field.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Secret)> {
        self.0.iter().map(|(field, key)| (field.as_str(), key))
    }
}

impl FromIterator<(String, Secret)> for Keys {
    fn from_iter<T: IntoIterator<Item = (String, Secret)>>(keys: T) -> Self {
        Self(keys.into_iter().collect())
    }
}

/// Shows the names only.
impl fmt::Debug for Keys {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_set().entries(self.0.keys()).finish()
    }
}

/// What one call can cost at most, before it is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Priced {
    /// The most.
    pub most: Cost,
    /// Whether the tool starts long work, so the run goes on in the background.
    pub waits: bool,
    /// The longest a run may take, in seconds.
    pub longest_seconds: u64,
}

/// Long work a run started, to be asked about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PollRequest {
    /// The run that started it.
    pub run: RunRequest,
    /// The name the service gave the work.
    pub work: String,
}

/// What a call gave, and what it cost.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunAnswer {
    /// What it gave.
    pub outcome: Outcome,
    /// What it cost: what the service said, or else what its price says about such an answer.
    pub cost: Cost,
    /// How many calls went out.
    pub calls: u32,
}

/// What a call gave.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    tag = "state"
)]
pub enum Outcome {
    /// A result.
    Found(Found),
    /// The request was good and the service found nothing.
    Nothing,
    /// Long work goes on: ask again with [`ToolRunner::poll`] after the pause.
    Working {
        /// The name the service gave the work.
        work: String,
        /// The seconds to wait before asking.
        pause_seconds: u64,
    },
}

/// A result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// The normal answer of the job: one result, or the list of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<Value>,
    /// How many rows the page has, for a list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<u64>,
    /// How many there are in all, where the service says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<Value>,
    /// The next page, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<Place>,
    /// What the service sent, when the request asked to keep it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<Value>,
}

contract! {
    /// Runs the tools that files describe, with the connection a workspace made for the service.
    ///
    /// An error never holds a credential, also where the service repeats one in its own message.
    pub trait ToolRunner = "tool.runner" @ 1, Connection {
        /// The most one call can cost, worked out from the files and the input. It calls nobody and reads no secret.
        fn price(RunRequest) -> Priced as "price", resend Safe;
        /// Makes the call. A repeat could be paid twice, so a lost answer is never asked again.
        fn run(RunRequest) -> RunAnswer as "run", resend Never;
        /// Asks how far long work is, and fetches the result when it is done.
        fn poll(PollRequest) -> RunAnswer as "poll", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn a_run_is_never_asked_again() {
        let operations = <dyn ToolRunner as Contract>::operations();
        let marks: Vec<(&str, Resend)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend))
            .collect();
        let expected = [
            ("price", Resend::Safe),
            ("run", Resend::Never),
            ("poll", Resend::Safe),
        ];
        assert_eq!(marks, expected);
        let name = <dyn ToolRunner as Contract>::CONTRACT.to_string();
        assert_eq!(name, "tool.runner@1");
    }

    #[test]
    fn an_outcome_names_its_state() {
        let working = Outcome::Working {
            work: "list 1".to_owned(),
            pause_seconds: 5,
        };
        let written = serde_json::to_value(&working).unwrap_or_default();
        let expected =
            serde_json::json!({ "state": "working", "work": "list 1", "pauseSeconds": 5 });
        assert_eq!(written, expected);
        let nothing = serde_json::to_value(Outcome::Nothing).unwrap_or_default();
        assert_eq!(nothing, serde_json::json!({ "state": "nothing" }));
    }
}
