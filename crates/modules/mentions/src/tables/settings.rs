// SPDX-License-Identifier: Apache-2.0
//! What a project wants of its prospects, who writes to them, and when to write again. Every step that adds, shortlists
//! or blocks sites takes this row first, so of two such steps at once the second sees what the first did.

use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::domain::pitches::message::Sender;

/// Who the pitches of the project are from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct SavedSender(pub(crate) Sender);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_settings")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// 0 until the targeting is saved, and one more with every save that changes it.
    pub(crate) targeting_revision: i32,
    /// The kinds of reasons that do not count.
    pub(crate) skip_reasons: Vec<String>,
    /// The languages to keep, or none for every language.
    pub(crate) languages: Vec<String>,
    /// Sites never to approach, each with the sites below it, in the order they were blocked.
    pub(crate) blocked_sites: Vec<String>,
    /// None until a person says who writes.
    #[sea_orm(column_type = "JsonBinary", nullable)]
    pub(crate) sender: Option<SavedSender>,
    /// How many days pass without an answer before a follow-up is due.
    pub(crate) follow_up_days: i32,
    /// The most follow-ups of a thread. 0 turns them off.
    pub(crate) follow_up_limit: i32,
    /// When a person last changed any of it. None while the row only stands for the project.
    pub(crate) changed_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
