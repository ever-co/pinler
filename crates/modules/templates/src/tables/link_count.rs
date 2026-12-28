// SPDX-License-Identifier: Apache-2.0
//! How often the links of texts were tried in the hour that is under way: by a workspace, by a project, and by a project
//! at a host.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_link_counts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    /// The id of only zeros counts all projects together.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// Without a name it counts all hosts together.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) host: String,
    pub(crate) since: OffsetDateTime,
    pub(crate) tries: i32,
}

impl ActiveModelBehavior for ActiveModel {}
