// SPDX-License-Identifier: Apache-2.0
//! What the operations of pitches answer beside the pitch itself.

use serde::Serialize;
use utoipa::ToSchema;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use crate::domain::pitches::kinds::PitchState;
use crate::domain::pitches::message::{Handoff, Sender};
use crate::domain::pitches::view::PitchView;
use crate::pitches::Counts;
use crate::tables::pitch;

/// Who pitches are from, after it was saved.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachSenderSaved)]
pub(crate) struct SenderSavedView {
    pub(crate) sender: Sender,
    #[schema(value_type = String)]
    pub(crate) default_opt_out: &'static str,
    /// Open pitches that got the new footer and went back to draft.
    pub(crate) pitches_updated: usize,
}

/// How many pitches are in each state.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[schema(as = PitchCounts)]
pub(crate) struct PitchCountsView {
    draft: u64,
    approved: u64,
    sent: u64,
    skipped: u64,
}

impl From<Counts> for PitchCountsView {
    fn from(counts: Counts) -> Self {
        Self {
            draft: counts.draft,
            approved: counts.approved,
            sent: counts.sent,
            skipped: counts.skipped,
        }
    }
}

/// One page of the pitches of a project.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = PitchList)]
pub(crate) struct PitchesView {
    pub(crate) pitches: Vec<PitchView>,
    pub(crate) total: u64,
    pub(crate) counts: PitchCountsView,
    pub(crate) limit: u64,
    pub(crate) offset: u64,
}

/// A pitch with the page it is about.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PitchDetail)]
pub(crate) struct PitchDetailView {
    #[serde(flatten)]
    pub(crate) pitch: PitchView,
    /// The page text as read when the pitch was prepared.
    #[schema(required = true)]
    pub(crate) page_text: Option<String>,
}

/// The approved message, ready to send.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PitchHandoff)]
pub(crate) struct HandoffView {
    pitch_id: Uuid,
    #[schema(schema_with = handed_states)]
    state: PitchState,
    content_hash: String,
    #[schema(required = true, format = Email)]
    to: Option<String>,
    subject: String,
    /// The text and its footer.
    text: String,
    /// Opens the mail app filled in. Null without a recipient, or when the text is too long for one address.
    #[schema(required = true)]
    mailto: Option<String>,
}

fn handed_states() -> Object {
    let states = [PitchState::Approved, PitchState::Sent];
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(states.map(PitchState::as_str)))
        .build()
}

impl HandoffView {
    pub(crate) fn of(row: pitch::Model, message: Handoff) -> Self {
        Self {
            pitch_id: row.id,
            state: row.state,
            content_hash: row.content_hash,
            to: message.to,
            subject: message.subject,
            text: message.text,
            mailto: message.mailto,
        }
    }
}

/// An entry of an approval of several pitches that was not approved.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PassedPitch)]
pub(crate) struct PassedView {
    /// Position of the entry in the request.
    pub(crate) index: usize,
    #[schema(required = true, format = Uuid)]
    pub(crate) pitch_id: Option<String>,
    pub(crate) reason: String,
}

/// How many entries were approved and skipped.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[schema(as = PitchBatchSummary)]
pub(crate) struct BatchSummary {
    approved: usize,
    skipped: usize,
}

/// What an approval of several pitches did.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = PitchBatchApproval)]
pub(crate) struct BatchView {
    approved: Vec<PitchView>,
    skipped: Vec<PassedView>,
    summary: BatchSummary,
}

impl BatchView {
    pub(crate) fn new(approved: Vec<PitchView>, skipped: Vec<PassedView>) -> Self {
        let summary = BatchSummary {
            approved: approved.len(),
            skipped: skipped.len(),
        };
        Self {
            approved,
            skipped,
            summary,
        }
    }
}
