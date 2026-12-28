// SPDX-License-Identifier: Apache-2.0
//! The versions of a pitch: a new text, the approval of a text by its hash, and the text that went out. Every step works
//! on a pitch the transaction holds.

use ever_pinler_core::contract::Call;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{Research, RunId};
use sea_orm::ActiveValue::Set;

use super::facts::{About, Facts};
use super::writes::drop_waiting;
use super::{fields_of, write};
use crate::domain::pitches::fields::Fields;
use crate::domain::pitches::kinds::{PitchOrigin, PitchState, SendRoute};
use crate::domain::pitches::message::Sender;
use crate::domain::pitches::sentences::APPROVED_BEFORE_WRITING;
use crate::domain::pitches::view::ProspectLabel;
use crate::domain::threads::kinds::PitchPurpose;
use crate::domain::threads::notices::{Seen, drafted};
use crate::neighbours::optional;
use crate::tables::pitch::{self, Checks};
use crate::threads;

/// An open pitch that is held, with what its checks depend on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Held<'a> {
    pub(crate) row: &'a pitch::Model,
    pub(crate) page: &'a ProspectLabel,
    pub(crate) facts: &'a Facts,
    pub(crate) sender: Option<&'a Sender>,
    pub(crate) quotable: Option<&'a str>,
}

impl Held<'_> {
    /// What the checks find in these parts now.
    pub(crate) fn checks(&self, fields: &Fields) -> Checks {
        let about = About::of(self.row, &self.page.host, self.quotable);
        self.facts.checks(&fields.draft(), about, self.sender)
    }
}

/// Keeps a new version. A change of what is sent drops the approval; one of the kind or the greeting name alone does
/// not. A pitch that stays as it is keeps its revision.
pub(crate) async fn save(
    cx: &ModuleContext,
    call: &Call,
    txn: &TenantTxn,
    held: Held<'_>,
    next: Fields,
    writer: PitchOrigin,
) -> ApiResult<pitch::Model> {
    let row = held.row;
    if next == fields_of(row) {
        return Ok(row.clone());
    }
    let content_hash = next.draft().content_hash();
    let is_new_text = content_hash != row.content_hash;
    let mut change = pitch::ActiveModel {
        id: Set(row.id),
        checks: Set(held.checks(&next)),
        content_hash: Set(content_hash),
        kind: Set(next.kind),
        recipient: Set(next.recipient),
        recipient_name: Set(next.recipient_name),
        target_url: Set(next.target_url),
        subject: Set(next.subject),
        body: Set(next.body),
        footer: Set(next.footer),
        revision: Set(row.revision + 1),
        updated_at: Set(cx.now()),
        ..Default::default()
    };
    if is_new_text {
        change.state = Set(PitchState::Draft);
        change.approved_hash = Set(None);
        change.approved_at = Set(None);
        change.origin = Set(writer);
    }
    let saved = write(txn, change).await?;
    let takes_over = is_new_text && writer != row.origin && writer != PitchOrigin::Person;
    if takes_over {
        record_draft(cx, call, txn, &saved, &held.page.address).await?;
    }
    Ok(saved)
}

/// Lets an alert say that somebody else than before wrote the pitch.
async fn record_draft(
    cx: &ModuleContext,
    call: &Call,
    txn: &TenantTxn,
    saved: &pitch::Model,
    page: &str,
) -> ApiResult<()> {
    let Some(research) = optional::<dyn Research>(cx, txn.scope()).await? else {
        return Ok(());
    };
    let seen = Seen {
        run: RunId::new(cx.ids()),
        project: ProjectId::from(saved.project_id),
        at: saved.updated_at,
    };
    let revision = saved.revision.unsigned_abs();
    let id = saved.id.to_string();
    let record = drafted(seen, &id, revision, saved.purpose, saved.origin, page);
    research.record(call, txn, record).await??;
    Ok(())
}

/// Keeps what the checks found, and with `approves` the approval of exactly the text that is there.
pub(crate) async fn checked(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &pitch::Model,
    checks: Checks,
    approves: bool,
) -> Result<pitch::Model, DbErr> {
    let now = cx.now();
    let mut change = pitch::ActiveModel {
        id: Set(row.id),
        checks: Set(checks),
        updated_at: Set(now),
        ..Default::default()
    };
    if approves {
        let dropped = drop_waiting(cx, txn, row, APPROVED_BEFORE_WRITING).await?;
        if dropped.is_some() {
            change.writing = Set(dropped);
        }
        change.state = Set(PitchState::Approved);
        change.approved_hash = Set(Some(row.content_hash.clone()));
        change.approved_at = Set(Some(now));
    }
    write(txn, change).await
}

/// Records that a person sent the approved text, in one step with its thread: a first pitch opens one, and a follow-up
/// or an answer means that we wrote last again.
pub(crate) async fn sent(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &pitch::Model,
    via: SendRoute,
    note: Option<String>,
) -> Result<pitch::Model, DbErr> {
    let now = cx.now();
    let mut thread = row.thread_id;
    if row.purpose == PitchPurpose::Pitch {
        thread = Some(threads::open(cx, txn, row).await?);
    } else if let Some(id) = thread {
        threads::wrote(cx, txn, row, id).await?;
    }
    let change = pitch::ActiveModel {
        id: Set(row.id),
        state: Set(PitchState::Sent),
        thread_id: Set(thread),
        sent_at: Set(Some(now)),
        sent_via: Set(Some(via)),
        sent_note: Set(note),
        updated_at: Set(now),
        ..Default::default()
    };
    write(txn, change).await
}
