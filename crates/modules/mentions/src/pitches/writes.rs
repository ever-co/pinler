// SPDX-License-Identifier: Apache-2.0
//! Where the write of a stored pitch stands. The row of the pitch holds it, so a step that approves or skips the pitch
//! and a write that starts can never both win.

use ever_pinler_core::name::JobKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::NewJob;
use ever_pinler_module_api::ModuleContext;
use sea_orm::ActiveValue::Set;

use super::write;
use crate::domain::pitches::writing::{Used, Writing};
use crate::tables::pitch::{self, LastWrite};

/// The job that asks the model for one pitch.
pub(crate) const WRITE: JobKind = JobKind::from_static("write-pitch");

/// Queues a write of a pitch that is held and has none going on, with its job.
pub(crate) async fn ask(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: &pitch::Model,
    writer_id: String,
) -> Result<pitch::Model, DbErr> {
    let asked = Writing::asked(writer_id, cx.now());
    cx.jobs().add(txn, NewJob::about(WRITE, held.id)).await?;
    keep(txn, held, asked).await
}

/// Keeps where the write of a pitch stands. It is no change of the pitch, so its revision and its place in the list stay.
pub(crate) async fn keep(
    txn: &TenantTxn,
    held: &pitch::Model,
    writing: Writing,
) -> Result<pitch::Model, DbErr> {
    let change = pitch::ActiveModel {
        id: Set(held.id),
        writing: Set(Some(LastWrite(writing))),
        ..Default::default()
    };
    write(txn, change).await
}

/// Ends the write of a held pitch that still waits, before it costs anything, and takes its job back. What to keep of it,
/// or nothing when none waits.
pub(crate) async fn drop_waiting(
    cx: &ModuleContext,
    txn: &TenantTxn,
    held: &pitch::Model,
    why: &str,
) -> Result<Option<LastWrite>, DbErr> {
    let waiting = held.writing.as_ref().map(|last| &last.0);
    let Some(waiting) = waiting.filter(|writing| writing.is_waiting()) else {
        return Ok(None);
    };
    cx.jobs().withdraw(txn, &WRITE, held.id).await?;
    let dropped = waiting.clone().failed(why, Used::default(), cx.now());
    Ok(Some(LastWrite(dropped)))
}
