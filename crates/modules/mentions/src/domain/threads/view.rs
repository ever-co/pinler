// SPDX-License-Identifier: Apache-2.0
//! What the operations of a thread answer, member by member as before.

use ever_pinler_core::moment;
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::kinds::{ReplyOrigin, ThreadState};
use super::requests::ReplyRequest;
use super::timing::{FollowUpSettings, ThreadTiming};
use crate::domain::pitches::view::{PitchView, ProspectLabel};

/// A thread, with the subject and the page of the pitch that opened it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachThread)]
pub(crate) struct ThreadView {
    pub(crate) id: Uuid,
    pub(crate) prospect_id: Uuid,
    pub(crate) prospect: ProspectLabel,
    /// The sent pitch that opened the thread.
    pub(crate) opening_pitch_id: Uuid,
    #[schema(required = true, format = Email)]
    pub(crate) recipient: Option<String>,
    #[schema(required = true)]
    pub(crate) recipient_name: Option<String>,
    /// The subject of the pitch that opened the thread.
    pub(crate) subject: String,
    #[schema(format = Uri)]
    pub(crate) target_url: String,
    pub(crate) state: ThreadState,
    /// What the latest reply asks for that only the person can decide.
    pub(crate) reasons: Vec<ReplyRequest>,
    pub(crate) follow_ups_sent: u32,
    #[serde(flatten)]
    pub(crate) follow_up: FollowUpView,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) last_outgoing_at: Option<OffsetDateTime>,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) last_incoming_at: Option<OffsetDateTime>,
    #[schema(required = true)]
    pub(crate) note: Option<String>,
    /// The page that carries the mention once the other side agreed.
    #[schema(required = true, format = Uri)]
    pub(crate) placement_url: Option<String>,
    /// When Pinler last read the placement page.
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) placement_checked_at: Option<OffsetDateTime>,
    /// Why the last read did not confirm the mention: the page does not name the product, is gone, or could not be read.
    #[schema(required = true)]
    pub(crate) placement_problem: Option<String>,
    pub(crate) revision: i32,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
}

/// What the time says about a thread now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachFollowUp)]
pub(crate) struct FollowUpView {
    pub(crate) follow_up_due: bool,
    /// When the next follow-up is due. Null outside sent or once the limit is reached.
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) follow_up_due_at: Option<OffsetDateTime>,
    /// The last follow-up went out and one more delay passed. The person or agent records no-answer.
    pub(crate) reads_as_no_answer: bool,
}

impl FollowUpView {
    pub(crate) fn new(
        timing: &ThreadTiming,
        settings: FollowUpSettings,
        now: OffsetDateTime,
    ) -> Self {
        Self {
            follow_up_due: timing.is_follow_up_due(settings, now),
            follow_up_due_at: timing.follow_up_due_at(settings),
            reads_as_no_answer: timing.reads_as_no_answer(settings, now),
        }
    }
}

/// A reply, as a person or an agent put it into its thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachReply)]
pub(crate) struct ReplyView {
    pub(crate) id: Uuid,
    pub(crate) thread_id: Uuid,
    pub(crate) text: String,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) received_at: OffsetDateTime,
    /// Who pasted it.
    pub(crate) origin: ReplyOrigin,
    pub(crate) requests: Vec<ReplyRequest>,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
}

/// One thread in the report of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachReportLine)]
pub(crate) struct ReportLine {
    pub(crate) thread_id: Uuid,
    pub(crate) prospect_id: Uuid,
    /// The page the pitch was about.
    #[schema(format = Uri)]
    pub(crate) page: String,
    pub(crate) host: String,
    #[schema(required = true)]
    pub(crate) title: Option<String>,
    #[schema(required = true)]
    pub(crate) recipient: Option<String>,
    pub(crate) state: ThreadState,
    /// When the opening pitch went out.
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) sent_at: Option<OffsetDateTime>,
    pub(crate) follow_ups_sent: u32,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) last_reply_at: Option<OffsetDateTime>,
    /// The page that carries the mention once the other side agreed.
    #[schema(required = true, format = Uri)]
    pub(crate) placement_url: Option<String>,
    /// When Pinler last read the placement page.
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) placement_checked_at: Option<OffsetDateTime>,
    /// Why the last read did not confirm the mention: the page does not name the product, is gone, or could not be read.
    #[schema(required = true)]
    pub(crate) placement_problem: Option<String>,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
}

/// A thread with the replies pasted into it and its messages.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[schema(as = OutreachThreadDetail)]
pub(crate) struct ThreadDetailView {
    #[serde(flatten)]
    pub(crate) thread: ThreadView,
    /// The oldest first.
    pub(crate) replies: Vec<ReplyView>,
    /// The pitch that opened the thread, then its follow-ups and answers.
    pub(crate) messages: Vec<PitchView>,
}
