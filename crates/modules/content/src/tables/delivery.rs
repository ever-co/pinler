// SPDX-License-Identifier: Apache-2.0
//! One event for one webhook, as a person sees it. The work itself and its schedule are in the table of jobs.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{ArticleEvent, SendState};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "content_deliveries")]
pub(crate) struct Model {
    /// The site sees it with every try, so it can tell a repeat.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) webhook_id: Uuid,
    pub(crate) article_id: Uuid,
    pub(crate) event: ArticleEvent,
    /// The version the event is about. A late delivery never sends a newer one.
    pub(crate) revision: i32,
    pub(crate) state: SendState,
    /// The tries that began since it was last sent by hand.
    pub(crate) attempts: i32,
    /// When the next try is due.
    pub(crate) available_at: OffsetDateTime,
    pub(crate) response_status: Option<i32>,
    /// Why the last try did not arrive, for the person.
    pub(crate) error: Option<String>,
    pub(crate) delivered_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
