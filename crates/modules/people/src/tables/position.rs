// SPDX-License-Identifier: Apache-2.0
//! Where somebody worked before. Where they work now is on their own row, because only that counts in a rule.

use sea_orm::entity::prelude::*;
use time::{Date, OffsetDateTime};

use super::source::By;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_positions")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) contact_id: Uuid,
    pub(crate) company_id: Uuid,
    pub(crate) role: Option<String>,
    pub(crate) from_day: Option<Date>,
    pub(crate) to_day: Option<Date>,
    pub(crate) written_by: By,
    pub(crate) written_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
