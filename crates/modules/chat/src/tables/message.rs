// SPDX-License-Identifier: Apache-2.0
//! One message of a conversation: what the person asked, or the answer with the steps the model took.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{Author, MessageState};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "chat_messages")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) conversation_id: Uuid,
    /// Its place in the conversation, from 0.
    pub(crate) position: i32,
    pub(crate) author: Author,
    /// Every text of it, joined.
    pub(crate) text: String,
    /// An answer in order: its texts and its steps, as `turn::Part` writes them. Empty for a person.
    pub(crate) parts: Json,
    /// What the person looked at when they asked: the page, its title, a selection.
    pub(crate) context: Option<Json>,
    pub(crate) state: MessageState,
    /// Why an answer failed, in a sentence a person reads.
    pub(crate) failure: Option<String>,
    /// The tokens the model read and wrote for it, where the model says.
    pub(crate) input_tokens: Option<i64>,
    pub(crate) output_tokens: Option<i64>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
