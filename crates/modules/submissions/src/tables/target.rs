// SPDX-License-Identifier: Apache-2.0
//! The destinations a campaign aims at, each proposed, approved or dropped, in the order of the goal's ranking.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::TargetState;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_campaign_targets")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) destination_id: String,
    pub(crate) state: TargetState,
    /// Its place in the goal's ranking when the campaign was last saved; a destination added by hand comes last.
    pub(crate) position: i32,
    /// When the person approved or dropped it.
    pub(crate) decided_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
