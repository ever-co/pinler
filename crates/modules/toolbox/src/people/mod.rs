// SPDX-License-Identifier: Apache-2.0
//! People search stays off until an owner of the workspace turns it on and names its purpose. While it is off every
//! tool and job about persons is refused, and a recipe leaves such a step out. Each change is kept with who made it,
//! when, and the purpose named.

pub(crate) mod table;

use ever_pinler_catalog_api::{Catalog, Recipe, Step, Tool};
use ever_pinler_core::problem::{FieldProblem, Problem};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _};

use table::{ActiveModel, Column, Entity, Model};

/// What a recipe notes about a step it left out.
pub(crate) const STEP_LEFT_OUT: &str = "people search is off in this workspace";
/// The shortest and the longest purpose, in characters.
const PURPOSE_LENGTH: (usize, usize) = (10, 500);
/// The most changes the history shows.
pub(crate) const MOST_CHANGES: u64 = 50;

/// Whether a tool finds or gives facts about persons, by itself or by its job.
pub(crate) fn is_personal(catalog: &Catalog, tool: &Tool) -> bool {
    tool.personal || catalog.job_of(tool).is_some_and(|job| job.personal)
}

/// Whether a step of a recipe asks about persons, by the tool it names or by its job.
pub(crate) fn is_personal_step(catalog: &Catalog, step: &Step) -> bool {
    let tool = step.tool.as_ref().and_then(|tool| catalog.tools.get(tool));
    let job = step.job.as_ref().and_then(|job| catalog.jobs.get(job));
    tool.is_some_and(|tool| is_personal(catalog, tool)) || job.is_some_and(|job| job.personal)
}

/// Whether a recipe has a step about persons that must not fail.
pub(crate) fn needs_people(catalog: &Catalog, recipe: &Recipe) -> bool {
    let steps = recipe.steps.iter();
    steps
        .filter(|step| !step.optional)
        .any(|step| is_personal_step(catalog, step))
}

fn own(txn: &TenantTxn) -> Select<Entity> {
    let workspace = txn.scope().workspace().uuid();
    Entity::find().filter(Column::WorkspaceId.eq(workspace))
}

/// The changes of the workspace, the latest first.
pub(crate) async fn changes(txn: &TenantTxn, limit: u64) -> Result<Vec<Model>, DbErr> {
    own(txn)
        .order_by_desc(Column::ChangedAt)
        .order_by_desc(Column::Id)
        .limit(limit)
        .all(txn.conn())
        .await
}

/// Whether people search is on in the workspace of the transaction.
pub(crate) async fn is_on_in(txn: &TenantTxn) -> Result<bool, DbErr> {
    let latest = changes(txn, 1).await?;
    Ok(latest.first().is_some_and(|change| change.turned_on))
}

/// Whether people search is on in a workspace.
pub(crate) async fn is_on(cx: &ModuleContext, scope: &TenantScope) -> Result<bool, DbErr> {
    let txn = cx.txn(scope).await?;
    let on = is_on_in(&txn).await?;
    txn.rollback().await?;
    Ok(on)
}

/// Keeps a change.
pub(crate) async fn add(txn: &TenantTxn, change: Model) -> Result<(), DbErr> {
    let mut row = ActiveModel::from(change);
    row.workspace_id = sea_orm::ActiveValue::Set(txn.scope().workspace().uuid());
    Entity::insert(row)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

/// The purpose without the spaces around it, or why it is refused. Turning people search on needs one.
pub(crate) fn checked_purpose(on: bool, purpose: Option<&str>) -> Result<Option<String>, Problem> {
    let purpose = purpose.map(str::trim).filter(|purpose| !purpose.is_empty());
    let (shortest, longest) = PURPOSE_LENGTH;
    let message = match purpose {
        None if on => Some(format!(
            "must say in {shortest} to {longest} characters what people search is for"
        )),
        None => None,
        Some(purpose) => {
            let length = purpose.chars().count();
            if length < shortest || length > longest {
                Some(format!("must be {shortest} to {longest} characters"))
            } else if purpose.chars().any(char::is_control) {
                Some("must be one line of text".to_owned())
            } else {
                None
            }
        }
    };
    if let Some(message) = message {
        let problem = FieldProblem {
            path: "purpose".to_owned(),
            message,
        };
        return Err(Problem::invalid(
            "Name the purpose of people search.",
            vec![problem],
        ));
    }
    Ok(purpose.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turning_people_search_on_needs_a_purpose_in_a_sentence() {
        let purpose = "  Find the work addresses of buyers who asked us for a demo.  ";
        assert_eq!(
            checked_purpose(true, Some(purpose)),
            Ok(Some(
                "Find the work addresses of buyers who asked us for a demo.".to_owned()
            ))
        );
        for wrong in [
            None,
            Some(""),
            Some("   "),
            Some("leads"),
            Some("a\nb and more words"),
        ] {
            assert!(checked_purpose(true, wrong).is_err(), "{wrong:?}");
        }
        assert!(checked_purpose(true, Some("a".repeat(501).as_str())).is_err());
        assert_eq!(checked_purpose(false, None), Ok(None));
        assert!(
            checked_purpose(false, Some("short")).is_err(),
            "a purpose given is checked"
        );
    }
}
