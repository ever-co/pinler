// SPDX-License-Identifier: Apache-2.0
//! The campaign of a product, one per project: the goal that ranks the destinations, how many it aims at, and the pace
//! that caps how many entries come due.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{Goal, Pace};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_campaigns")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) goal: Goal,
    /// The targets it aims at, approved ones included.
    pub(crate) size: i32,
    /// The entries that may go out in each window.
    pub(crate) pace_count: i32,
    pub(crate) pace_per: Pace,
    /// A paused campaign keeps its targets and has nothing due.
    pub(crate) paused: bool,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
