// SPDX-License-Identifier: Apache-2.0
//! Each time an owner turned people search on or off in a workspace, with the purpose named. The latest row holds.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_people_switches")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Whether people search is on from then on.
    pub(crate) turned_on: bool,
    /// What people search is for, in the owner's words. Needed to turn it on.
    pub(crate) purpose: Option<String>,
    /// Who changed it, in the words of the history of runs.
    pub(crate) changed_by: String,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
