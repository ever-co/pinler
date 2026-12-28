// SPDX-License-Identifier: Apache-2.0
//! The most a workspace, or one of its integration keys, may spend on tools in a day and in a month.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_budgets")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Whose spending it holds: `workspace`, or `key:<id>` for one integration key.
    pub(crate) holder: String,
    /// The most in US dollars from midnight to midnight, in UTC.
    pub(crate) day_usd: Option<f64>,
    /// The most in US dollars in a calendar month, in UTC.
    pub(crate) month_usd: Option<f64>,
    pub(crate) changed_at: OffsetDateTime,
    /// Who set it, in the words of the history of runs.
    pub(crate) changed_by: String,
}

impl ActiveModelBehavior for ActiveModel {}
