// SPDX-License-Identifier: Apache-2.0
//! A start without an account. It counts against the limits of a network and of a day, and goes with the visitor.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_visitor_starts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    #[sea_orm(unique)]
    pub(crate) person_id: Uuid,
    #[sea_orm(unique)]
    pub(crate) visitor_workspace_id: Uuid,
    /// A keyed hash of the network. The address itself is nowhere.
    pub(crate) network_key: Vec<u8>,
    /// The random part of the calculation, so that each is good for one start.
    #[sea_orm(unique)]
    pub(crate) challenge: Vec<u8>,
    pub(crate) projects_taken: i32,
    pub(crate) runs_taken: i32,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
