// SPDX-License-Identifier: Apache-2.0
//! Everything one person and a project wrote to each other about one record.

use sea_orm::entity::prelude::*;
use time::{Date, OffsetDateTime};

use super::kinds::{ConversationKind, ConversationState};
use super::words::Words;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "inbox_conversations")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) contact_id: Uuid,
    pub(crate) record_module: String,
    pub(crate) record_kind: String,
    pub(crate) record_id: Uuid,
    pub(crate) kind: ConversationKind,
    /// What it is about, in words for the team. It can be the subject of a mail.
    #[sea_orm(column_type = "Text")]
    pub(crate) title: Words,
    pub(crate) state: ConversationState,
    /// When a conversation that was put off comes back.
    pub(crate) later_until: Option<OffsetDateTime>,
    pub(crate) given_to: Option<Uuid>,
    /// Since when an answer waits.
    pub(crate) waits_since: Option<OffsetDateTime>,
    /// The last day the person is away, when they said one.
    pub(crate) away_until: Option<Date>,
    pub(crate) last_at: OffsetDateTime,
    /// The last thing the person wrote themselves.
    pub(crate) last_word_id: Option<Uuid>,
    /// Counts the changes. Whoever changes the row says which count it read.
    pub(crate) turn: i32,
    pub(crate) created_at: OffsetDateTime,
    /// When so many mails came in a day that the words of the later ones were left out.
    pub(crate) flooded_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
