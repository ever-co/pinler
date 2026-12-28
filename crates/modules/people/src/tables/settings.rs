// SPDX-License-Identifier: Apache-2.0
//! How a project keeps people, one row a project once somebody changed it.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::source::By;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_settings")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// Two rows that are surely one person are merged without a question.
    pub(crate) merge_when_sure: bool,
    /// Addresses nobody told their owners about stay beyond their day.
    pub(crate) keep_untold: bool,
    /// Why they stay, in the words of whoever said so.
    pub(crate) keep_untold_why: Option<String>,
    pub(crate) by: By,
    pub(crate) at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
