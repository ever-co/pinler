// SPDX-License-Identifier: Apache-2.0
//! Whose project an id is, and when the server looks at the proof of its site again. A row is written with its project
//! and goes with it.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "projects_index")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Empty while nothing proves the site.
    pub(crate) look_again_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
