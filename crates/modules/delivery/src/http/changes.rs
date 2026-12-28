// SPDX-License-Identifier: Apache-2.0
//! Putting people and companies on the list, and taking an entry off it.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_delivery_api::{
    DeliverySuppression as _, EntryId, LiftEntry, OwnerInPerson, ReadFor, check_why,
    entry_not_found, wrong_entry,
};
use ever_pinler_events::{AuditEntry, Door};
use ever_pinler_http::{ApiResult, Body, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{CompanyDomain, WrittenAddress};
use ever_pinler_plugin_api::tool::{Member, ToolHints, ToolNote};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

use super::names::ByHandLevel;
use super::views::{EntryView, who_acted};
use super::writers::Writers;
use super::{answered, open, who};
use crate::access;
use crate::blocks::ByHand;
use crate::tables::block;

const NEITHER: &str = "must be an e-mail address or a domain";

pub(crate) fn add_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("add_do_not_write"))
        .description("Put up to 500 addresses or companies on the list of whom nobody writes to. A domain stands for everybody at that company. They get no newsletter and no personal letter any more, from this project or from every project of the workspace. Add somebody because the person you work for says so, or because the person asked for it. Only an owner takes an entry back, in person, so check the addresses first.")
        .hints(
            ToolHints::writes()
                .destructive(false)
                .idempotent(true)
                .open_world(false),
        )
        .rename(Member::path("id"), "projectId")
}

/// Whom nobody writes to from now on.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = DoNotWriteInput)]
pub(crate) struct NewEntries {
    /// Each one an address, or the domain of a company, such as example.com.
    #[schema(min_items = 1, max_items = 500, max_length = 320)]
    entries: Vec<String>,
    /// Whether it holds for this project or for every project of the workspace.
    level: ByHandLevel,
    /// Why, for whoever reads the list later. Up to 500 characters.
    #[schema(required = false, max_length = 500)]
    note: Option<String>,
}

/// What came of it.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteAdded)]
pub(crate) struct AddedView {
    /// How many are new on the list.
    added: usize,
    /// How many were on it already, or were given twice.
    already_there: usize,
    /// How many messages that waited for them were stopped.
    stopped: u64,
}

/// An address, or the domain of a company. Nothing for a text that is neither.
fn read(text: &str) -> Option<ReadFor> {
    let text = text.trim();
    let domain = text.strip_prefix('@').unwrap_or(text);
    if domain.contains('@') {
        let address = WrittenAddress::from(text).read().ok()?;
        return Some(ReadFor::Address(address));
    }
    CompanyDomain::read(domain).ok().map(ReadFor::Company)
}

/// All of them, or the refusal that names each one that is wrong.
fn read_all(entries: &[String]) -> Result<Vec<ReadFor>, Problem> {
    let mut wrong = Vec::new();
    let mut found = Vec::with_capacity(entries.len());
    for (at, text) in entries.iter().enumerate() {
        if let Some(read) = read(text) {
            found.push(read);
            continue;
        }
        wrong.push(FieldProblem {
            path: format!("entries.{at}"),
            message: NEITHER.to_owned(),
        });
    }
    if wrong.is_empty() {
        return Ok(found);
    }
    Err(wrong_entry(wrong))
}

/// Put people or companies on the list
///
/// From now on nobody of this project, or of the workspace, writes a newsletter or a personal letter to them. Either all of
/// them come on the list or none. Whoever is on it already stays as they are. Which project noted somebody is not said.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/do-not-write",
    operation_id = "addDoNotWrite",
    tag = "Delivery",
    params(("id" = Uuid, Path, description = "The project.")),
    request_body = NewEntries,
    responses(
        (status = 200, description = "Successful response.", body = AddedView),
        (status = 409, description = "A domain belongs to a mailbox provider, or it is your own.")
    )
)]
pub(crate) async fn add_do_not_write(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(id): Path<Uuid>,
    Body(input): Body<NewEntries>,
) -> ApiResult<Json<AddedView>> {
    let by = who(&caller)?;
    let read = read_all(&input.entries)?;
    let opened = open(&cx, &caller, id).await?;
    let note = input.note.map(|note| note.trim().to_owned());
    let said = ByHand {
        project: opened.project,
        level: input.level.into(),
        note: note.filter(|note| !note.is_empty()),
        by,
    };
    let service = &opened.service;
    let added = service.add_by_hand(&opened.call, &opened.txn, read, &said);
    let added = answered(added.await)?;
    opened.txn.commit().await?;
    Ok(Json(AddedView {
        added: added.new,
        already_there: added.there,
        stopped: added.stopped,
    }))
}

/// Which entry.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct EntryPath {
    id: Uuid,
    entry_id: Uuid,
}

/// Why somebody may be written to again.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[schema(as = DoNotWriteLiftInput)]
pub(crate) struct WhyInput {
    /// 10 to 500 characters. It stays in the history of the entry.
    why: String,
}

/// What an owner took back.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = DoNotWriteLifted)]
pub(crate) struct LiftedEntryView {
    /// The entry as it is now, with the one cause that was lifted.
    entry: EntryView,
    /// Whether another cause of the same entry is left, so that it still holds.
    still_holds: bool,
}

fn audit(caller: &Principal, cause: &block::Model) -> AuditEntry {
    AuditEntry::by_caller(access::LIFTED, caller, Door::Api)
        .detail("project", cause.project_id.to_string())
        .detail("entry", cause.id.to_string())
}

/// Take one entry off the list
///
/// Only an owner does it, in person, one by one and with a reason. A dead address, a mail marked as spam and what somebody
/// here put on the list can be taken back like this. What the person said themselves only they take back, by joining
/// again, and what the law or an erased person asks for stays. The entry stays readable with who lifted it, when and why.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/do-not-write/{entryId}/lift",
    operation_id = "liftDoNotWrite",
    tag = "Delivery",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("entryId" = Uuid, Path, description = "The cause to lift, as the list names it.")
    ),
    request_body = WhyInput,
    responses(
        (status = 200, description = "Successful response.", body = LiftedEntryView),
        (status = 403, description = "Only an owner lifts this, in person."),
        (status = 409, description = "The person has to lift it themselves, or nobody can.")
    )
)]
pub(crate) async fn lift_do_not_write(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path(path): Path<EntryPath>,
    Body(input): Body<WhyInput>,
) -> ApiResult<Json<LiftedEntryView>> {
    let owner = OwnerInPerson::of(&caller)?;
    check_why(&input.why)?;
    let opened = open(&cx, &caller, path.id).await?;
    let entry = EntryId(path.entry_id);
    let list = opened.list();
    let before = list.cause(entry).await?.ok_or_else(entry_not_found)?;
    let asked = LiftEntry::ByOwner {
        entry,
        why: input.why,
        owner,
    };
    let lifted = opened.service.lift(&opened.call, &opened.txn, asked).await;
    answered(lifted)?;
    if before.lifted_at.is_none() {
        cx.audit()
            .write(&opened.txn, audit(&caller, &before))
            .await?;
    }
    let cause = list.cause(entry).await?.ok_or_else(entry_not_found)?;
    let still_holds = list.still_says(&cause).await?;
    opened.txn.commit().await?;
    let writers = Writers::of(&cx, &caller, who_acted(&cause)).await?;
    let entry = EntryView::own(cause.clone(), vec![cause], &writers);
    Ok(Json(LiftedEntryView { entry, still_holds }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_an_address_or_the_domain_of_a_company() {
        let ines = WrittenAddress::from("ines@example.com").read();
        assert_eq!(
            read(" Ines@Example.com "),
            Some(ReadFor::Address(ines.expect("an address")))
        );
        let acme = CompanyDomain::read("acme.example").expect("a domain");
        for text in ["acme.example", "@acme.example", "ACME.example "] {
            assert_eq!(read(text), Some(ReadFor::Company(acme.clone())), "{text}");
        }
    }

    #[test]
    fn every_text_that_is_neither_is_named() {
        let entries = ["ines@example.com", "nobody", "a@b@c", ""].map(str::to_owned);
        let refused = read_all(&entries).expect_err("a refusal");
        let paths: Vec<&str> = refused.errors.iter().map(|one| one.path.as_str()).collect();
        assert_eq!(paths, ["entries.1", "entries.2", "entries.3"]);
        assert!(refused.errors.iter().all(|one| one.message == NEITHER));
    }
}
