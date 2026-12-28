// SPDX-License-Identifier: Apache-2.0
//! Starting a run, for a person, an agent or another module. It is checked against its supplier the way the old app
//! checked it, stored queued and handed to its job in one transaction. A request key keeps a repeat from starting a
//! second run: the same request answers the run as it is now, another request with the key is refused.
//!
//! Beyond the scope of a key, the demo runs only what reads saved evidence, and a visitor has ten runs before they sign
//! up.

use ever_pinler_core::contract::Call;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_core::problem::Problem;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_identity_api::{RunPlace, Visitors};
use ever_pinler_jobs::NewJob;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::Project;
use ever_pinler_research_api::UNSUPPORTED_OPERATION;
use ever_pinler_stable_json::canonical;
use serde_json::Value;
use uuid::Uuid;

use crate::collect::COLLECT;
use crate::runs::{self, NewRun};
use crate::series::series_of;
use crate::supplier::{Asked, Supplier};
use crate::tables::run;

/// The sentence of the demo, which keeps saved evidence only.
const NO_LIVE_RESEARCH: &str = "The demo runs no live research. Import a captured answer or a saved page, or open your own workspace to collect live results.";
/// The sentence of a request key another request used.
const KEY_TAKEN: &str = "This idempotency key belongs to another request.";

/// A run to start.
pub(crate) struct Start {
    pub(crate) project: Project,
    /// The key as it is stored, with whose key it is.
    pub(crate) key: Option<String>,
    pub(crate) asked: Asked,
}

/// Starts a run for the workspace of a call: a repeated key answers its run, the supplier is checked, a visitor takes
/// one of their runs, and the run is stored queued with its job.
pub(crate) async fn start(
    cx: &ModuleContext,
    call: &Call,
    Start {
        project,
        key,
        asked,
    }: Start,
) -> ApiResult<run::Model> {
    let scope = call.scope()?;
    let id = project.id.0;
    let txn = cx.txn(&scope).await?;
    let earlier = replayed(&txn, id, key.as_deref(), &asked).await?;
    txn.rollback().await?;
    if let Some(earlier) = earlier {
        return Ok(earlier);
    }
    let supplier = usable(cx, call, &asked, InDemo::Refused).await?;
    supplier.plan(cx, call, asked.request(&project)).await?;
    let new = NewRun {
        id: cx.ids().next(),
        project: id,
        schedule: None,
        request_key: key.clone(),
        provider: asked.provider.clone(),
        capability: asked.capability.clone(),
        input: asked.input.clone(),
        series: series_for(&project, &supplier, &asked),
        at: cx.now(),
    };
    let run_id = new.id;
    let txn = cx.txn(&scope).await?;
    let stored = runs::insert(&txn, scope.workspace().0, new).await?;
    let row = if stored {
        take_place(cx, call, &txn, &asked).await?;
        cx.jobs().add(&txn, NewJob::about(COLLECT, run_id)).await?;
        runs::find(&txn, id, run_id).await?
    } else {
        replayed(&txn, id, key.as_deref(), &asked).await?
    };
    let row = row.ok_or_else(|| ApiError::internal("a stored run could not be read"))?;
    txn.commit().await?;
    Ok(row)
}

/// Whether what is stored was asked for by the same request.
pub(crate) fn same_request(asked: &Asked, provider: &str, capability: &str, input: &Value) -> bool {
    let same_input = canonical(input) == canonical(&Value::Object(asked.input.clone()));
    provider == asked.provider && capability == asked.capability && same_input
}

/// The refusal of a key that another request used.
pub(crate) fn key_taken() -> Problem {
    Problem::conflict("request_key_taken", KEY_TAKEN)
}

/// The run an earlier request with this key started, or the refusal of a key another request used.
async fn replayed(
    txn: &TenantTxn,
    project: Uuid,
    key: Option<&str>,
    asked: &Asked,
) -> ApiResult<Option<run::Model>> {
    let Some(key) = key else {
        return Ok(None);
    };
    let Some(found) = runs::by_key(txn, project, key).await? else {
        return Ok(None);
    };
    if !same_request(asked, &found.provider_id, &found.capability, &found.input) {
        return Err(key_taken().into());
    }
    Ok(Some(found))
}

/// The supplier of a run, refused as the old app refused it: an offer it lacks, then the demo when the call works
/// there, then a supplier that is off or not set up.
pub(crate) async fn usable(
    cx: &ModuleContext,
    call: &Call,
    asked: &Asked,
    in_demo: InDemo,
) -> ApiResult<Supplier> {
    let supplier = Supplier::named(cx, &call.scope()?, &asked.provider).await?;
    let supplier = supplier.ok_or_else(|| Problem::bad_request(UNSUPPORTED_OPERATION))?;
    let is_offered = supplier.offer(&asked.capability).is_some();
    let in_the_demo = in_demo == InDemo::Refused;
    let demo = in_the_demo.then(|| demo_refusal(call, asked)).flatten();
    if let Some(refusal) = demo.filter(|_| is_offered) {
        return Err(refusal.into());
    }
    if let Some(refusal) = supplier.refusal(&asked.capability) {
        return Err(refusal.into());
    }
    Ok(supplier)
}

/// Whether the demo refuses what reads more than saved evidence. A price is read there too, since it calls nobody.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InDemo {
    Refused,
    Priced,
}

pub(crate) fn series_for(project: &Project, supplier: &Supplier, asked: &Asked) -> String {
    let samples = supplier.sample_fields(&asked.capability);
    series_of(
        project,
        &asked.provider,
        &asked.capability,
        &asked.input,
        &samples,
    )
}

fn works_in(call: &Call, kind: WorkspaceKind) -> bool {
    call.workspace
        .is_some_and(|workspace| workspace.kind == kind)
}

/// The refusal of the demo for a run that would ask a supplier, when the call works in the demo.
fn demo_refusal(call: &Call, asked: &Asked) -> Option<Problem> {
    let refused = works_in(call, WorkspaceKind::Demo) && !reads_saved_evidence(asked);
    refused.then(|| Problem::forbidden("DEMO_UNAVAILABLE", NO_LIVE_RESEARCH))
}

/// Imported answers and saved page snapshots are read inside Pinler: nothing is fetched and nothing is billed.
fn reads_saved_evidence(asked: &Asked) -> bool {
    if asked.provider == "answer-evidence" {
        return asked.capability == "answers";
    }
    let html = asked.input.get("html").and_then(Value::as_str);
    let has_snapshot = html.is_some_and(|html| !html.is_empty());
    asked.provider == "page-audit" && asked.capability == "audit" && has_snapshot
}

/// Takes the place of one run in the workspace of a visitor, inside the transaction that stores it. Everybody else has
/// as many as they like.
async fn take_place(
    cx: &ModuleContext,
    call: &Call,
    txn: &TenantTxn,
    asked: &Asked,
) -> ApiResult<()> {
    if !works_in(call, WorkspaceKind::Visitor) {
        return Ok(());
    }
    let visitors = cx.service::<dyn Visitors>(txn.scope()).await?;
    let place = RunPlace {
        audit_pages: pages_of(asked.input.get("maxPages")),
    };
    visitors.take_run(call, txn, place).await??;
    Ok(())
}

/// The pages a run asks to audit, read as the old app read them: a number, or a text that holds one. Anything else asks
/// for none.
fn pages_of(value: Option<&Value>) -> u32 {
    let number = match value {
        Some(Value::Number(number)) => number.as_f64(),
        Some(Value::String(text)) => text.trim().parse::<f64>().ok(),
        _ => None,
    };
    let pages = number.filter(|pages| pages.is_finite() && *pages > 0.0);
    pages.map_or(0, whole_pages)
}

/// The pages a part of one more page asks for, at most as many as a whole number holds.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the number is above zero, whole and capped at the largest whole number first"
)]
fn whole_pages(pages: f64) -> u32 {
    pages.ceil().min(f64::from(u32::MAX)) as u32
}

#[cfg(test)]
mod tests {
    use serde_json::{Map, json};

    use super::*;

    fn asked(provider: &str, capability: &str, input: Value) -> Asked {
        let input = match input {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        Asked {
            provider: provider.to_owned(),
            capability: capability.to_owned(),
            input,
        }
    }

    #[test]
    fn only_saved_evidence_is_read_in_the_demo() {
        let html = json!({ "html": "<p>Saved</p>" });
        assert!(reads_saved_evidence(&asked(
            "answer-evidence",
            "answers",
            json!({})
        )));
        assert!(reads_saved_evidence(&asked(
            "page-audit",
            "audit",
            html.clone()
        )));
        assert!(!reads_saved_evidence(&asked(
            "page-audit",
            "audit",
            json!({ "html": "" })
        )));
        assert!(!reads_saved_evidence(&asked(
            "answer-evidence",
            "rank",
            json!({})
        )));
        assert!(!reads_saved_evidence(&asked("made-up-serp", "audit", html)));
    }

    #[test]
    fn the_pages_of_a_run_are_read_as_before() {
        assert_eq!(pages_of(None), 0);
        assert_eq!(pages_of(Some(&json!(10))), 10);
        assert_eq!(pages_of(Some(&json!(10.5))), 11);
        assert_eq!(pages_of(Some(&json!(" 25 "))), 25);
        assert_eq!(pages_of(Some(&json!("many"))), 0);
        assert_eq!(pages_of(Some(&json!(-3))), 0);
        assert_eq!(pages_of(Some(&json!(1e12))), u32::MAX);
    }
}
