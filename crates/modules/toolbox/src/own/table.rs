// SPDX-License-Identifier: Apache-2.0
//! A service a workspace describes itself: the files of the service and of its tools, in the layout of the catalog.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_own_services")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// The id of the service, which starts the id of each of its tools.
    pub(crate) service: String,
    /// The files by their path in the layout of the catalog, such as `providers/<service>/tools/<tool>.yaml`.
    pub(crate) files: Json,
    pub(crate) changed_at: OffsetDateTime,
    /// Who wrote them, in the words of the history of runs.
    pub(crate) changed_by: String,
}

impl ActiveModelBehavior for ActiveModel {}
