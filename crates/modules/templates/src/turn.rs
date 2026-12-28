// SPDX-License-Identifier: Apache-2.0
//! The row in "Your turn" of a text that waits for a yes. A template has one, however many languages wait.

use std::collections::BTreeMap;

use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::name::{AreaId, RecordKind, TurnKind};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::record::RecordRef;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::{ModuleContext, OpenPage, OpenRecords, TurnDecl, Unavailable};
use ever_pinler_projects_api::ProjectId;
use ever_pinler_turns_api::{CloseTurn, HowClosed, OpenTurn, OrderGroup, TurnForm, TurnsList};
use uuid::Uuid;

use crate::access::APPROVE;
use crate::tables::item;
use crate::{ID, items, versions};

const APPROVAL: TurnKind = TurnKind::from_static("templates.approval");
const TEMPLATE: RecordKind = RecordKind::from_static("template");
const RECORD: &str = "{record}";

/// The page where a person approves the texts of a template, below the address of its project.
pub(crate) fn page(template: Uuid) -> String {
    address().replace(RECORD, &template.to_string())
}

fn address() -> String {
    format!("/campaigns/templates/{RECORD}/approve")
}

pub(crate) fn declared() -> Vec<TurnDecl> {
    let form = TurnForm {
        kind: APPROVAL,
        record: TEMPLATE,
        sentence: "Read version {number} of {name}".to_owned(),
        button: "Read".to_owned(),
        address: address(),
        names_a_person: false,
        group: OrderGroup::ByHand,
        permission: APPROVE,
        may_wait: true,
        area: AreaId::from_static("campaigns"),
    };
    vec![TurnDecl::new(form, Unread)]
}

/// Opens the row of each of these templates when a version of it waits. When none does, the row is closed as `ended` says,
/// and it stays as it was when this call ended no question. Without the list, everything goes on.
pub(crate) async fn follow(
    cx: &ModuleContext,
    txn: &TenantTxn,
    caller: &Principal,
    templates: &[Uuid],
    ended: Option<HowClosed>,
) -> ApiResult<()> {
    let turns = match cx.service::<dyn TurnsList>(&TenantScope::of(caller)).await {
        Ok(turns) => turns,
        Err(why @ Unavailable::Failed(_)) => return Err(why.into()),
        Err(_) => return Ok(()),
    };
    let call = cx.call(&caller.workspace);
    // Held first and read afterwards, so an approval of somebody else is over or has not begun.
    let held = items::hold_each(txn, templates).await?;
    let waiting = versions::numbers_waiting(txn, templates).await?;
    for template in templates {
        let item = held.iter().find(|item| item.id == *template);
        let item = item.filter(|item| item.archived_at.is_none());
        let waits = item.and_then(|item| row(item, &waiting));
        if let Some(row) = waits {
            turns.open(&call, txn, row).await??;
            continue;
        }
        let Some(how) = ended else { continue };
        let row = CloseTurn {
            kind: APPROVAL,
            record: record(*template),
            how,
            actor: Actor::of(caller).unwrap_or(Actor::Module(ID)),
        };
        turns.close(&call, txn, row).await?;
    }
    Ok(())
}

fn record(template: Uuid) -> RecordRef {
    RecordRef::new(ID, TEMPLATE, template)
}

/// The row of a template, when something of it waits. It names the version in the main language, or the first one.
fn row(item: &item::Model, waiting: &BTreeMap<Uuid, Vec<(String, i32)>>) -> Option<OpenTurn> {
    let waiting = waiting.get(&item.id)?;
    let main = waiting
        .iter()
        .find(|(language, _)| *language == item.language);
    let (_, number) = main.or_else(|| waiting.first())?;
    Some(OpenTurn {
        kind: APPROVAL,
        record: record(item.id),
        project: ProjectId::from(item.project_id),
        values: BTreeMap::from([
            ("number".to_owned(), number.to_string()),
            ("name".to_owned(), item.name.clone()),
        ]),
        due_at: None,
        for_whom: None,
        contact: None,
    })
}

/// Finds the templates with a version somebody asked a yes for.
struct Unread;

#[async_trait]
impl OpenRecords for Unread {
    async fn page(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        page: &OpenPage,
    ) -> ApiResult<Vec<OpenTurn>> {
        let mut rows = Vec::new();
        let mut after = page.after;
        // A template without a row is no end of the list, so this goes on until the page is full.
        while rows.len() < page.limit as usize {
            let items = items::hold_after(txn, page.project, after, page.limit).await?;
            let Some(last) = items.last() else { break };
            after = Some(last.id);
            let ids: Vec<Uuid> = items.iter().map(|item| item.id).collect();
            let waiting = versions::numbers_waiting(txn, &ids).await?;
            rows.extend(items.iter().filter_map(|item| row(item, &waiting)));
        }
        rows.truncate(page.limit as usize);
        Ok(rows)
    }
}
