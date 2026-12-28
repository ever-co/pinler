// SPDX-License-Identifier: Apache-2.0
//! One message of a conversation, without its text.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{AnswerClass, AutomaticKind, By, Direction, SenderProof, SortedBy, Way};
use super::words::Words;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_messages")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) conversation_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) contact_id: Uuid,
    pub(crate) direction: Direction,
    pub(crate) way: Way,
    /// The mailbox it was read in, or the service that handed it over.
    pub(crate) mailbox_id: Option<Uuid>,
    /// Whether the mailbox took it for spam.
    pub(crate) was_spam: bool,
    /// Who the project knows by the address it came from. A colleague can answer in the conversation of somebody else.
    pub(crate) writer_id: Option<Uuid>,
    /// The address it came from. Anybody can write one into a mail.
    #[sea_orm(column_type = "Text", nullable)]
    pub(crate) written_from: Option<Words>,
    /// Whether the server that received it says that it really came from there.
    pub(crate) sender_proof: Option<SenderProof>,
    /// Whether what it says was left out, because so many came that day.
    pub(crate) left_out: bool,
    pub(crate) happened_at: OffsetDateTime,
    pub(crate) taken_at: OffsetDateTime,
    /// The number the mail carries. An answer names it.
    pub(crate) mail_number: Option<String>,
    /// The same as a hash of one length, by which a mail is found again.
    pub(crate) number_hash: Option<Vec<u8>>,
    /// The message of `delivery` that this one is, when it is ours.
    pub(crate) sent_id: Option<Uuid>,
    /// The message of `delivery` that this one answers, when it is theirs.
    pub(crate) answers_id: Option<Uuid>,
    /// Who the mail went out from: this one, or the one it answers. The same holds for the next four.
    pub(crate) sender_id: Option<Uuid>,
    pub(crate) group_id: Option<Uuid>,
    pub(crate) version_module: Option<String>,
    pub(crate) version_kind: Option<String>,
    pub(crate) version_id: Option<Uuid>,
    /// What kind of automatic answer it is. Nothing for a person.
    pub(crate) automatic: Option<AutomaticKind>,
    pub(crate) class: Option<AnswerClass>,
    pub(crate) sure: Option<bool>,
    pub(crate) sorted_by: Option<SortedBy>,
    /// Who noted it, when it did not come as a mail.
    pub(crate) noted_by: Option<By>,
    /// What whoever handed it over calls it, so that the same call twice is one message.
    pub(crate) key: Option<String>,
    /// A hash of everything that came with the key. Another content under the same key is a mistake.
    pub(crate) key_content: Option<Vec<u8>>,
}

impl ActiveModelBehavior for ActiveModel {}
