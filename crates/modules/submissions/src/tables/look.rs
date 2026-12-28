// SPDX-License-Identifier: Apache-2.0
//! When Pinler last looked for new destinations for a project, and when it looks next.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_looks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// The first look, which took stock: what it saw is not new.
    pub(crate) first_looked_at: OffsetDateTime,
    pub(crate) looked_at: OffsetDateTime,
    pub(crate) next_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
