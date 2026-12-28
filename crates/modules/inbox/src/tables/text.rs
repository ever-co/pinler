// SPDX-License-Identifier: Apache-2.0
//! What a message says. It is apart from the message, so that no list ever reads a text.

use sea_orm::entity::prelude::*;

use super::words::{Attached, Words};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_texts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) message_id: Uuid,
    #[sea_orm(column_type = "Text", nullable)]
    pub(crate) subject: Option<Words>,
    /// The whole text, with the mail it quotes.
    #[sea_orm(column_type = "Text")]
    pub(crate) text: Words,
    /// Whether something was longer than it may be and is cut.
    pub(crate) shortened: bool,
    /// What hangs on the mail, without its contents.
    #[sea_orm(column_type = "JsonBinary", nullable)]
    pub(crate) attachments: Option<Attached>,
}

impl ActiveModelBehavior for ActiveModel {}
