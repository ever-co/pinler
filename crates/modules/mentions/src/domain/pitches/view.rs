// SPDX-License-Identifier: Apache-2.0
//! What the operations of a pitch answer, member by member as before.

use ever_pinler_core::moment;
use ever_pinler_page_text::{ContactKind, ContactPoint};
use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa::openapi::{Object, ObjectBuilder, Type};
use uuid::Uuid;

use super::checks::Check;
use super::kinds::{ConsentRegion, PitchKind, PitchOrigin, PitchState, SendRoute, WriteState};
use super::message::Sender;
use super::sentences::DEFAULT_OPT_OUT;
use crate::domain::pitches::writing::Writing;
use crate::domain::threads::kinds::PitchPurpose;
use crate::tables::kinds::PageState;

/// The page a pitch or a thread is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = PitchProspect)]
pub(crate) struct ProspectLabel {
    #[schema(format = Uri)]
    pub(crate) address: String,
    pub(crate) host: String,
    #[schema(required = true)]
    pub(crate) title: Option<String>,
}

/// A pitch.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = Pitch)]
pub(crate) struct PitchView {
    pub(crate) id: Uuid,
    pub(crate) prospect_id: Uuid,
    pub(crate) prospect: ProspectLabel,
    pub(crate) kind: PitchKind,
    pub(crate) state: PitchState,
    #[schema(required = true, format = Email)]
    pub(crate) recipient: Option<String>,
    #[schema(required = true)]
    pub(crate) recipient_name: Option<String>,
    /// The page of the project's own site the pitch proposes.
    #[schema(format = Uri)]
    pub(crate) target_url: String,
    pub(crate) subject: String,
    pub(crate) body: String,
    /// Built from the saved sender.
    pub(crate) footer: String,
    /// Set when the site is British or Canadian, where e-mail to one person needs more care.
    #[schema(required = true)]
    pub(crate) consent_region: Option<ConsentRegion>,
    pub(crate) checks: Vec<Check>,
    /// Send it to approve this exact version.
    pub(crate) content_hash: String,
    /// The current version is the approved one.
    pub(crate) approved: bool,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) approved_at: Option<OffsetDateTime>,
    #[schema(minimum = 1)]
    pub(crate) revision: i32,
    /// Who wrote the current text.
    pub(crate) origin: PitchOrigin,
    #[schema(required = true)]
    pub(crate) writing: Option<WritingView>,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) sent_at: Option<OffsetDateTime>,
    #[schema(required = true)]
    pub(crate) sent_via: Option<SendRoute>,
    #[schema(required = true)]
    pub(crate) sent_note: Option<String>,
    #[schema(required = true)]
    pub(crate) skip_reason: Option<String>,
    /// Pinler could read the page when the pitch was prepared.
    pub(crate) page_read: bool,
    /// The thread the message belongs to. A first pitch gets it once sent.
    #[schema(required = true)]
    pub(crate) thread_id: Option<Uuid>,
    /// A first pitch, a follow-up or an answer to a reply. Follow-ups and answers need no link to the project's pages.
    pub(crate) purpose: PitchPurpose,
    /// When the last message to the same site was sent, where a first pitch would be another one. Nothing holds it back,
    /// so the person should know. Given where pitches are read, one or a list of them.
    #[serde(with = "moment::option", skip_serializing_if = "Option::is_none")]
    #[schema(value_type = String, format = DateTime, required = false)]
    pub(crate) site_written_at: Option<OffsetDateTime>,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) created_at: OffsetDateTime,
    #[serde(with = "moment")]
    #[schema(value_type = String, format = DateTime)]
    pub(crate) updated_at: OffsetDateTime,
}

/// The last write a model was asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = PitchWriting)]
pub(crate) struct WritingView {
    pub(crate) state: WriteState,
    #[schema(required = true)]
    pub(crate) writer_id: Option<String>,
    #[schema(required = true)]
    pub(crate) error: Option<String>,
    #[schema(required = true)]
    pub(crate) model: Option<String>,
    #[schema(required = true)]
    pub(crate) input_tokens: Option<u64>,
    #[schema(required = true)]
    pub(crate) output_tokens: Option<u64>,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) requested_at: Option<OffsetDateTime>,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) started_at: Option<OffsetDateTime>,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) finished_at: Option<OffsetDateTime>,
}

impl From<Writing> for WritingView {
    fn from(writing: Writing) -> Self {
        Self {
            state: writing.state,
            writer_id: Some(writing.writer_id),
            error: writing.error,
            model: writing.used.model,
            input_tokens: writing.used.input_tokens,
            output_tokens: writing.used.output_tokens,
            requested_at: Some(writing.requested_at),
            started_at: writing.started_at,
            finished_at: writing.finished_at,
        }
    }
}

/// A way to reach whoever runs a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[schema(as = ContactPoint)]
pub(crate) struct ContactPointView {
    #[schema(schema_with = contact_kinds)]
    kind: ContactKind,
    /// An e-mail address, a person's name or a page address.
    value: String,
    /// The link text or name shown next to it.
    #[schema(required = true)]
    label: Option<String>,
    /// The page it was found on.
    #[schema(format = Uri)]
    page: String,
    /// A shared mailbox such as editor@ rather than one person's address.
    role: bool,
}

fn contact_kinds() -> Object {
    let kinds = ["email", "author", "author-page", "contact-page"];
    ObjectBuilder::new()
        .schema_type(Type::String)
        .enum_values(Some(kinds))
        .build()
}

impl From<ContactPoint> for ContactPointView {
    fn from(point: ContactPoint) -> Self {
        Self {
            kind: point.kind,
            value: point.value,
            label: point.label,
            page: point.page,
            role: point.role,
        }
    }
}

/// How to reach whoever runs the page of a prospect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ProspectContacts)]
pub(crate) struct ContactsView {
    pub(crate) prospect_id: Uuid,
    /// Null until the page was read for its contacts.
    #[schema(required = true)]
    pub(crate) state: Option<PageState>,
    #[serde(with = "moment::option")]
    #[schema(value_type = Option<String>, format = DateTime, required = true)]
    pub(crate) checked_at: Option<OffsetDateTime>,
    pub(crate) contacts: Vec<ContactPointView>,
}

/// Who the pitches of a project are from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = OutreachSenderSettings)]
pub(crate) struct SenderView {
    /// Null until somebody saved one.
    #[schema(required = true)]
    pub(crate) sender: Option<Sender>,
    /// The opt-out line Pinler suggests.
    #[schema(value_type = String)]
    pub(crate) default_opt_out: &'static str,
}

impl SenderView {
    pub(crate) const fn new(sender: Option<Sender>) -> Self {
        Self {
            sender,
            default_opt_out: DEFAULT_OPT_OUT,
        }
    }
}
