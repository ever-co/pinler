// SPDX-License-Identifier: Apache-2.0
//! The pause of a project: it keeps what it has and calls no supplier. The samples ahead are taken back; no slow answer
//! is collected, no answer is read, no source is imported and no model is asked until it resumes. A slot of a paused
//! project that a worker holds already ends skipped, with the pause as its reason.

use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::ModuleContext;
use uuid::Uuid;

use crate::importing::import_soon;
use crate::labelling;
use crate::planning::plan_soon;
use crate::reading::read_soon;
use crate::sampling;
use crate::store::imports::imports_of;
use crate::store::pauses::{pause, paused_since, resume};
use crate::store::slots;

/// Whether a project is paused now, read on its own.
pub(crate) async fn is_paused(
    cx: &ModuleContext,
    scope: &TenantScope,
    project: Uuid,
) -> Result<bool, DbErr> {
    let txn = cx.txn(scope).await?;
    Ok(paused_since(&txn, project).await?.is_some())
}

/// Takes back every slot of a paused project that still waits: one never asked goes, one between two attempts ends
/// skipped.
pub(crate) async fn take_back_waiting(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: Uuid,
) -> Result<(), DbErr> {
    for slot in slots::rest(txn, project, cx.now()).await? {
        sampling::withdraw(cx, txn, slot).await?;
    }
    Ok(())
}

/// Pauses a project, inside the transaction of the request.
pub(crate) async fn start(cx: &ModuleContext, txn: &TenantTxn, project: Uuid) -> Result<(), DbErr> {
    pause(txn, cx.ids(), project, cx.now()).await?;
    take_back_waiting(cx, txn, project).await
}

/// Ends the pause of a project, and goes on with all that waited for it.
pub(crate) async fn end(cx: &ModuleContext, txn: &TenantTxn, project: Uuid) -> Result<(), DbErr> {
    if !resume(txn, project).await? {
        return Ok(());
    }
    plan_soon(cx, txn, project).await?;
    read_soon(cx, txn, project).await?;
    cx.jobs()
        .add(txn, labelling::after_save(project, cx.now()))
        .await?;
    for import in imports_of(txn, project).await? {
        import_soon(cx, txn, import.id).await?;
    }
    Ok(())
}
