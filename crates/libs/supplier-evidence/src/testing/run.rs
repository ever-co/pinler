// SPDX-License-Identifier: Apache-2.0
//! Runs a plugin on a recording.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::env::Env;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_research_provider_api::{ProviderClient, ResearchProvider, RunResult};
use ever_pinler_stable_json::canonical;
use ever_pinler_test_utils::{call_in, two_workspaces};
use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::macros::datetime;

use super::old_calls::{OldCall, OldEnd, OldPlan};
use super::replay::Replay;
use crate::values::text;

/// The moment of the recordings, `moment` in `tests/golden/extensions/generate.mjs`.
const RECORDED_AT: OffsetDateTime = datetime!(2026-12-10 09:00 UTC);

/// The provider `plugin` builds for an account with these credentials and these variables, which calls through
/// `outbound`.
///
/// # Errors
///
/// When the plugin builds none.
pub fn provider_with(
    plugin: &dyn Plugin,
    credentials: &BTreeMap<String, String>,
    settings: &Map<String, Value>,
    outbound: Arc<dyn Outbound>,
) -> Answer<Arc<dyn ResearchProvider>> {
    let mut registrar = Registrar::default();
    plugin.register(&mut registrar);
    let registration = registrar.into_registrations().into_iter().next();
    let registration = registration.expect("the plugin registers a provider");
    let contract = (registration.factory)(host_with(plugin, credentials, settings, outbound))?;
    Ok(contract
        .get::<dyn ResearchProvider>()
        .expect("a research provider"))
}

/// What the host gives `plugin` for an account with these credentials and these variables. Its calls go through
/// `outbound`.
pub fn host_with(
    plugin: &dyn Plugin,
    credentials: &BTreeMap<String, String>,
    settings: &Map<String, Value>,
    outbound: Arc<dyn Outbound>,
) -> HostHandle {
    let manifest = plugin.manifest();
    let set = settings
        .iter()
        .map(|(name, value)| (name.clone(), text(Some(value)).to_owned()));
    let env = Env::from_source(set.collect::<HashMap<String, String>>());
    let env = env.declared(&manifest.env).expect("the declared variables");
    let secrets = credentials
        .iter()
        .map(|(name, value)| (name.clone(), Secret::new(value.as_str())));
    HostHandle::builder(manifest.id, Arc::new(FixedClock::at(RECORDED_AT)))
        .env(env)
        .credentials(Credentials::new(secrets.collect()))
        .outbound(outbound)
        .build()
}

/// What differs between the old code and `plugin` over all these runs, in words.
pub async fn differences(plugin: &dyn Plugin, calls: &[OldCall]) -> Vec<String> {
    let mut found = Vec::new();
    for call in calls {
        found.extend(difference(plugin, call).await);
    }
    found
}

/// What differs in one run: the requests, their number and the end.
pub async fn difference(plugin: &dyn Plugin, old: &OldCall) -> Vec<String> {
    let replay = Arc::new(Replay::new(old.exchanges.clone()));
    let answer = answer(plugin, old, Arc::clone(&replay)).await;
    let mut found = replay.differences();
    found.extend(end_differs(&old.end, &answer));
    found.extend(shows_a_key(plugin, old, &answer));
    found
        .into_iter()
        .map(|one| format!("{}: {one}", old.name))
        .collect()
}

async fn answer(plugin: &dyn Plugin, old: &OldCall, replay: Arc<Replay>) -> Answer<RunResult> {
    let manifest = plugin.manifest();
    let credentials = account(plugin, old);
    let filled: BTreeSet<&str> = credentials.keys().map(String::as_str).collect();
    let host = host_with(plugin, &credentials, &old.settings, replay.clone());
    let connected = manifest.credentials.is_complete(&filled) && plugin.configured(&host).is_ok();
    let provider = provider_with(plugin, &credentials, &old.settings, replay)?;
    let client = ProviderClient::new(provider, &manifest);
    let [workspace, _] = two_workspaces();
    client
        .run(&call_in(&workspace), old.request.clone(), connected)
        .await
}

/// The credentials as the host gives them: those of the workspace alone, or those of the operator.
pub(super) fn account(plugin: &dyn Plugin, old: &OldCall) -> BTreeMap<String, String> {
    let fields = plugin.manifest().credentials.fields.into_iter();
    let values = fields.filter_map(|field| {
        let value = match (&old.credentials, field.variable) {
            (Some(saved), _) => saved.get(&field.name),
            (None, Some(variable)) => old.settings.get(&variable),
            (None, None) => None,
        };
        let value = text(value).to_owned();
        (!value.is_empty()).then_some((field.name, value))
    });
    values.collect()
}

fn end_differs(old: &OldEnd, new: &Answer<RunResult>) -> Option<String> {
    let same = match (old, new) {
        (OldEnd::Result(result), Ok(new)) => {
            let new = serde_json::to_value(new).unwrap_or_default();
            canonical(result) == with_plain_stand_ins(&canonical(&new))
        }
        (OldEnd::Failed(sentence), Err(CallError { log, .. })) => sentence == log,
        (OldEnd::Refused | OldEnd::Broken, Err(_)) => true,
        _ => false,
    };
    let shown = || match new {
        Ok(new) => canonical(&json!(new)),
        Err(error) => format!("the failure {error}"),
    };
    let was = || match old {
        OldEnd::Result(result) => canonical(result),
        other => format!("{other:?}"),
    };
    (!same).then(|| {
        format!(
            "it ended with\n    {}\n  and not with\n    {}",
            shown(),
            was()
        )
    })
}

/// A recording has `<key:2>` in the place of a key, also inside an address. An address writes the brackets of the
/// stand-in with percent signs; the key itself had none.
fn with_plain_stand_ins(text: &str) -> String {
    let mut parts = text.split("%3Ckey:");
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain.push_str("<key:");
        plain.push_str(&part.replacen("%3E", ">", 1));
    }
    plain
}

/// A failure is written to a log, so it may hold nothing of the account.
fn shows_a_key(plugin: &dyn Plugin, old: &OldCall, answer: &Answer<RunResult>) -> Option<String> {
    let error = answer.as_ref().err()?;
    let written = format!("{error:?}");
    let mut account = account(plugin, old).into_values();
    let shown = account.any(|value| written.contains(&value));
    shown.then(|| "the failure shows the key".to_owned())
}

/// What differs between the plans of the old code and those of `plugin`. A plan the old code refused must be refused
/// with the same sentence, or with any sentence for a person where the old one was a technical list. An operation the
/// plugin does not offer must be refused; which words that gets is up to the client of the contract.
pub async fn plan_differences(plugin: &dyn Plugin, plans: &[OldPlan]) -> Vec<String> {
    let nobody = Arc::new(Replay::new(Vec::new()));
    let manifest = plugin.manifest();
    let offers = manifest
        .provides
        .iter()
        .flat_map(|provided| &provided.offers);
    let offered: BTreeSet<&str> = offers.map(|offer| offer.key.as_str()).collect();
    let account = manifest.credentials.fields.iter();
    let account = account
        .map(|field| (field.name.clone(), "made-up".to_owned()))
        .collect();
    let provider = provider_with(plugin, &account, &Map::new(), nobody).expect("a provider");
    let [workspace, _] = two_workspaces();
    let call = call_in(&workspace);
    let mut found = Vec::new();
    for old in plans {
        let new = provider.plan(&call, old.request.clone()).await;
        let written = new.as_ref().map(|plan| {
            json!({
                "meteredRuns": plan.metered_runs,
                "plannedCalls": plan.planned_calls,
                "units": plan.units,
            })
        });
        let same = match (&old.plan, &written) {
            (Some(plan), Ok(written)) => canonical(plan) == canonical(written),
            (None, Err(_)) if !offered.contains(old.request.operation.as_str()) => true,
            (None, Err(error)) => match &old.sentence {
                Some(sentence) => error.person.as_ref() == Some(sentence),
                None => error.person.is_some(),
            },
            _ => false,
        };
        if !same {
            let was = (&old.plan, &old.sentence);
            found.push(format!("{}: planned {written:?} and not {was:?}", old.name));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stand_in_for_a_key_is_the_same_inside_an_address() {
        let written = "https://example.com/goto?id=%3Ckey:2%3E&q=%3Ckey:11%3E&more=%3Cb%3E";
        let recorded = "https://example.com/goto?id=<key:2>&q=<key:11>&more=%3Cb%3E";
        assert_eq!(with_plain_stand_ins(written), recorded);
        assert_eq!(with_plain_stand_ins(recorded), recorded);
    }
}
