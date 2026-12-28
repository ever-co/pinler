// SPDX-License-Identifier: Apache-2.0
//! The ways to reach whoever runs the page of a prospect, as its own site shows them.

use axum::Json;
use axum::extract::State;
use ever_pinler_auth::SignedIn;
use ever_pinler_core::name::ToolName;
use ever_pinler_http::{ApiResult, Path};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_page_text::{ContactKind, ContactPoint, contact_points};
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_plugin_api::tool::{Member, ToolBody, ToolHints, ToolNote};
use uuid::Uuid;

use super::open;
use super::prospects::{found, no_prospect};
use crate::domain::pitches::recipient::merge_contacts;
use crate::domain::pitches::view::{ContactPointView, ContactsView};
use crate::page_reader;
use crate::prospects as store;
use crate::tables::kinds::PageState;
use crate::tables::prospect;

pub(crate) fn list_tool() -> ToolNote {
    ToolNote::new(ToolName::from_static("list_prospect_contacts"))
        .description("List the ways to reach whoever runs a prospect's page, as the page and its site's contact page showed them when last read: addresses from mailto links and the page text, the author's name and page, and the contact page. Role addresses such as editor@ are marked. State null means they were never read.")
        .hints(ToolHints::reads().open_world(false))
        .rename(Member::path("id"), "projectId")
}

pub(crate) fn refresh_tool() -> ToolNote {
    let hints = ToolHints::writes().destructive(false).idempotent(true);
    ToolNote::new(ToolName::from_static("refresh_prospect_contacts"))
        .changes(super::shown::prospect("Looks for the contacts of this page again."))
        .description("Read a prospect's page and, when it links one, its site's contact page, both on that site only, and keep the contact points they show. Nothing is guessed or verified.")
        .hints(hints.open_world(true))
        .rename(Member::path("id"), "projectId")
        .body(ToolBody::EmptyObject)
}

fn view(row: prospect::Model) -> ContactsView {
    let contacts = row.contacts.unwrap_or_default().0;
    ContactsView {
        prospect_id: row.id,
        state: row.contacts_state,
        checked_at: row.contacts_checked_at,
        contacts: contacts.into_iter().map(ContactPointView::from).collect(),
    }
}

/// The contact points of a page, with the addresses of the contact page it links: two reads at most, on its site only.
async fn read(outbound: &dyn Outbound, address: &str) -> (PageState, Vec<ContactPoint>) {
    let page = page_reader::read(outbound, address).await;
    if page.state != PageState::Found {
        return (page.state, Vec::new());
    }
    let contacts = contact_points(&page.source, &page.url);
    let mut linked = contacts.iter();
    let Some(linked) = linked.find(|contact| contact.kind == ContactKind::ContactPage) else {
        return (page.state, contacts);
    };
    let more = page_reader::read_within(outbound, &linked.value, address).await;
    let mut addresses = contact_points(&more.source, &more.url);
    addresses.retain(|contact| contact.kind == ContactKind::Email);
    (page.state, merge_contacts(contacts, addresses))
}

/// List the contact points of a prospect
///
/// The ways to reach whoever runs the page, as the page and its site's contact page showed them when they were last read.
/// State null means they were never read.
#[utoipa::path(
    get,
    path = "/v1/projects/{id}/prospects/{prospectId}/contacts",
    operation_id = "listProspectContacts",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("prospectId" = Uuid, Path, description = "The prospect.")
    ),
    responses((status = 200, description = "Successful response.", body = ContactsView))
)]
pub(crate) async fn list_prospect_contacts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prospect_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ContactsView>> {
    let opened = open(&cx, &caller, id).await?;
    Ok(Json(view(found(&cx, &opened, prospect_id).await?)))
}

/// Read the contact points of a prospect
///
/// Reads the page and, when it links one, its site's contact page, both on that site only. Keeps addresses from mailto
/// links and the page text, the author from the byline and structured data, author pages and the contact page. Nothing is
/// guessed or verified; role addresses such as editor@ are marked.
#[utoipa::path(
    post,
    path = "/v1/projects/{id}/prospects/{prospectId}/contacts/refresh",
    operation_id = "refreshProspectContacts",
    tag = "Mentions",
    params(
        ("id" = Uuid, Path, description = "The project."),
        ("prospectId" = Uuid, Path, description = "The prospect.")
    ),
    responses((status = 200, description = "Successful response.", body = ContactsView))
)]
pub(crate) async fn refresh_prospect_contacts(
    State(cx): State<ModuleContext>,
    SignedIn(caller): SignedIn,
    Path((id, prospect_id)): Path<(Uuid, Uuid)>,
) -> ApiResult<Json<ContactsView>> {
    let opened = open(&cx, &caller, id).await?;
    let row = found(&cx, &opened, prospect_id).await?;
    let (state, contacts) = read(&cx.outbound_for(&opened.scope), &row.address).await;
    let txn = cx.txn(&opened.scope).await?;
    let kept = store::keep_contacts(&cx, &txn, opened.id, row.id, state, contacts).await?;
    let kept = kept.ok_or_else(no_prospect)?;
    txn.commit().await?;
    Ok(Json(view(kept)))
}
