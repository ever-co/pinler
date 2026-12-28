// SPDX-License-Identifier: Apache-2.0
//! What a method is answered. A method reaches nothing by itself, so this is the one place that reads and writes for
//! it: only what the manifest of its plugin names, only reads outside of a send, and in a send only the writes the
//! person's approval covers.

use std::sync::{Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError, Contract as _, read_input, write_json};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_destination_api::{
    Answering, DestinationPages, Fetched, PageAsked, Question, Reply, is_named, not_named,
};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{CallOptions, HttpRequest, Outbound, Redirects};
use ever_pinler_source_control_api::{Effect, Repository, SourceClient, SourceControl, effect_of};
use serde::Serialize;
use serde_json::Value;
use url::Url;

use crate::approval::Approval;
use crate::build::Readers;
use crate::read::pages;

/// The longest wait for an address a method reads.
const TIMEOUT_MS: u64 = 15_000;
/// The largest answer that is read.
const LARGEST_ANSWER: u64 = 10_000_000;

/// The source-control host a method is answered with.
#[derive(Clone, Copy)]
pub(crate) enum Host<'a> {
    /// The one with the account that sends.
    Sending(&'a SourceClient),
    /// The one the workspace reads with, looked for when a method first asks.
    Reading(&'a Readers<'a>),
}

/// Answers the questions of one method about one entry.
pub(crate) struct Outside<'a> {
    pub(crate) call: &'a Call,
    /// The manifest of the plugin. The library's own methods have none: they are code of this module.
    pub(crate) manifest: Option<&'a Manifest>,
    pub(crate) env: &'a DeclaredEnv,
    pub(crate) outbound: &'a dyn Outbound,
    pub(crate) host: Host<'a>,
    /// The person's yes, in a send alone.
    pub(crate) approval: Option<Approval<'a>>,
    /// What the host named so far.
    pub(crate) known: Known,
}

/// What is kept from one question to the next.
#[derive(Default)]
pub(crate) struct Known {
    source: Mutex<Option<SourceClient>>,
    fork: Mutex<Option<String>>,
}

fn kept<T: Clone>(place: &Mutex<Option<T>>) -> Option<T> {
    place.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn keep<T>(place: &Mutex<Option<T>>, value: T) {
    *place.lock().unwrap_or_else(PoisonError::into_inner) = Some(value);
}

/// The refusal of a write no person said yes to.
fn not_approved(operation: &str) -> CallError {
    let log = format!("the method asked for {operation} and the approval does not cover it");
    CallError::permanent("not_approved", log).person(
        "Pinler stopped here: the plugin for this destination asked to change something the approval does not cover.",
    )
}

/// The refusal of a change outside of a send, also when the manifest names the contract.
fn only_looks(operation: &str) -> CallError {
    let log = format!("the method asked for {operation}, a change, in a task that only looks");
    CallError::permanent("not_named", log).person(
        "Pinler stopped here: the plugin for this destination asked to change something while it was only to look.",
    )
}

fn answered<T: Serialize>(answer: Answer<T>) -> Reply {
    answer.and_then(|value| write_json(&value))
}

impl Outside<'_> {
    async fn source(&self) -> Answer<SourceClient> {
        let readers = match self.host {
            Host::Sending(client) => return Ok(client.clone()),
            Host::Reading(readers) => readers,
        };
        if let Some(found) = kept(&self.known.source) {
            return Ok(found);
        }
        let found = readers.source().await.map_err(|error| {
            let missing = CallError::retry("source_missing", "no source-control host is on");
            missing.person(error.problem.message)
        })?;
        keep(&self.known.source, found.clone());
        Ok(found)
    }

    /// One read of the host, or nothing for an operation a method may not ask.
    async fn read(&self, operation: &str, input: Value) -> Answer<Option<Reply>> {
        let client = match self.source().await {
            Ok(client) => client,
            Err(error) => return Ok(Some(Err(error))),
        };
        let (host, call) = (client.source(), self.call);
        Ok(Some(match operation {
            "file" => answered(client.file(call, read_input(input)?).await),
            "exists" => answered(client.exists(call, read_input(input)?).await),
            "read-file" => answered(client.read_file(call, read_input(input)?).await),
            "facts" => answered(host.facts(call, read_input(input)?).await),
            "head" => answered(host.head(call, read_input(input)?).await),
            "thread" => answered(host.thread(call, read_input(input)?).await),
            "mentions" => answered(host.mentions(call, read_input(input)?).await),
            "branch-head" => answered(host.branch_head(call, read_input(input)?).await),
            "find-pull" => answered(host.find_pull(call, read_input(input)?).await),
            "pull-state" => answered(host.pull_state(call, read_input(input)?).await),
            "find-issue" => answered(host.find_issue(call, read_input(input)?).await),
            _ => return Ok(None),
        }))
    }

    /// One change of the host: in a send alone, and only when the approval covers it.
    async fn write(&self, operation: &str, input: Value) -> Answer<Reply> {
        let Some(approval) = &self.approval else {
            return Err(only_looks(operation));
        };
        let fork = kept(&self.known.fork);
        if !approval.covers(operation, &input, fork.as_deref())? {
            return Err(not_approved(operation));
        }
        let client = match self.source().await {
            Ok(client) => client,
            Err(error) => return Ok(Err(error)),
        };
        let (host, call) = (client.source(), self.call);
        Ok(match operation {
            "fork" => {
                let fork: Answer<Repository> = host.fork(call, read_input(input)?).await;
                if let Ok(fork) = &fork {
                    keep(&self.known.fork, fork.repository.clone());
                }
                answered(fork)
            }
            "ensure-branch" => answered(host.ensure_branch(call, read_input(input)?).await),
            "write-file" => answered(client.write_file(call, read_input(input)?).await),
            "open-pull" => answered(host.open_pull(call, read_input(input)?).await),
            "open-issue" => answered(host.open_issue(call, read_input(input)?).await),
            _ => return Err(not_approved(operation)),
        })
    }

    async fn page(&self, asked: PageAsked) -> Reply {
        let page = pages::page(
            self.outbound,
            &asked.url,
            &asked.site,
            &asked.terms,
            &asked.addresses,
        );
        write_json(&page.await)
    }
}

/// What a public address answers, read through the guarded client with a limit on its time and its size.
pub(crate) async fn fetched(outbound: &dyn Outbound, url: &str) -> Reply {
    let address = Url::parse(url)
        .map_err(|error| CallError::permanent("bad_address", format!("{url}: {error}")))?;
    let options = CallOptions {
        timeout_ms: TIMEOUT_MS,
        max_bytes: LARGEST_ANSWER,
        // The answer that leads elsewhere is the answer: no host the manifest does not name is asked.
        redirects: Redirects::Return,
        ..CallOptions::default()
    };
    let request = HttpRequest::get(address)
        .header("accept", "application/json")
        .options(options);
    let answer = outbound.send(request).await;
    let answer =
        answer.map_err(|failure| CallError::retry("unreachable", format!("{failure:?}")))?;
    write_json(&Fetched {
        status: answer.status,
        body: String::from_utf8_lossy(&answer.body.0).into_owned(),
    })
}

#[async_trait]
impl Answering for Outside<'_> {
    async fn answer(&self, question: &Question) -> Answer<Reply> {
        let is_given = self.manifest.is_none_or(|manifest| {
            is_named(manifest, question, |name| {
                self.env.get(name).map(str::to_owned)
            })
        });
        if !is_given {
            return Err(not_named(question));
        }
        let (contract, operation, input) = match question {
            Question::Get { url } => return Ok(fetched(self.outbound, url).await),
            Question::Call {
                contract,
                operation,
                input,
            } => (contract, operation.as_str(), input.clone()),
        };
        if *contract == <dyn DestinationPages>::CONTRACT && operation == "read" {
            return Ok(self.page(read_input(input)?).await);
        }
        if *contract == <dyn SourceControl>::CONTRACT {
            if effect_of(operation) == Effect::Changes {
                return self.write(operation, input).await;
            }
            let read = self.read(operation, input).await?;
            return read.ok_or_else(|| not_named(question));
        }
        Err(not_named(question))
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::testing::recorded::Recorded;
    use serde_json::json;

    use super::*;

    #[tokio::test]
    async fn an_address_that_leads_to_another_host_is_not_followed() {
        let exchanges = json!({ "exchanges": [{
            "name": "it moved",
            "request": { "url": "/v0.1/servers/one" },
            "answer": { "status": 302, "headers": { "location": "https://elsewhere.example.net/one" } },
        }] });
        // A request no exchange fits stops the test, so a second one would not go unseen.
        let registry = Recorded::from_files(&[&exchanges.to_string()]);
        let answer = fetched(&registry, "https://registry.example.test/v0.1/servers/one").await;
        assert_eq!(
            answer.map(|answer| answer["status"].clone()),
            Ok(json!(302))
        );
        let asked = registry.asked();
        let [request] = asked.as_slice() else {
            panic!("one request: {asked:?}");
        };
        assert_eq!(request.options.timeout_ms, 15_000);
        assert_eq!(request.options.max_bytes, 10_000_000);
    }
}
