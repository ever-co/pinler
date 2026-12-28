// SPDX-License-Identifier: Apache-2.0
//! A reply the other side sent, as a person or an agent pasted it into its thread. Its text stands nowhere else.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::thread::Requests;
use crate::domain::threads::kinds::ReplyOrigin;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_replies")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) thread_id: Uuid,
    pub(crate) text: String,
    pub(crate) received_at: OffsetDateTime,
    pub(crate) origin: ReplyOrigin,
    /// What the text asks for that only the person decides.
    #[sea_orm(column_type = "JsonBinary")]
    pub(crate) requests: Requests,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
