// SPDX-License-Identifier: Apache-2.0
//! A workspace's connection to a service: the fields that are not secret, such as the address of its own server, and its
//! keys, sealed.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "toolbox_connections")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// The id of the service.
    pub(crate) service: String,
    /// The fields of the connection that are not secret, by their id, as they were checked.
    pub(crate) open: Json,
    /// Its keys, sealed for the workspace and this use, with the service inside the seal. No read shows them.
    pub(crate) sealed_keys: Option<Vec<u8>>,
    /// Who saved them, in the words of the history of runs.
    pub(crate) changed_by: String,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
