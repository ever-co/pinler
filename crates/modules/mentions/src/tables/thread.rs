// SPDX-License-Identifier: Apache-2.0
//! A thread: what follows a pitch that a person sent, with one recipient. The pitch that opened it names it.

use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::domain::threads::kinds::ThreadState;
use crate::domain::threads::requests::ReplyRequest;

/// What a reply asks for that only the person decides.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Requests(pub(crate) Vec<ReplyRequest>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_threads")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) prospect_id: Uuid,
    /// None when the pitch went out through a form of the site.
    pub(crate) recipient: Option<String>,
    pub(crate) recipient_name: Option<String>,
    pub(crate) state: ThreadState,
    /// What the latest reply asks for.
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) reasons: Requests,
    pub(crate) follow_ups_sent: i32,
    /// When we wrote last.
    pub(crate) last_outgoing_at: Option<OffsetDateTime>,
    /// When they wrote last.
    pub(crate) last_incoming_at: Option<OffsetDateTime>,
    pub(crate) note: Option<String>,
    /// The page that carries the mention once the other side agreed.
    pub(crate) placement_url: Option<String>,
    /// When that page was last read.
    pub(crate) placement_checked_at: Option<OffsetDateTime>,
    /// Why the last read did not confirm the mention.
    pub(crate) placement_problem: Option<String>,
    /// When the page last had its turn in the daily round, read or not.
    pub(crate) placement_round_at: Option<OffsetDateTime>,
    pub(crate) revision: i32,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
