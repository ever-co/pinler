// SPDX-License-Identifier: Apache-2.0
//! A browser somebody is signed in with.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_sessions")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) person_id: Uuid,
    /// A keyed hash of what the cookie carries. The token itself is nowhere.
    #[sea_orm(unique)]
    pub(crate) token_digest: Vec<u8>,
    /// False for a cookie that goes when the browser closes.
    pub(crate) remembered: bool,
    pub(crate) network_address: Option<String>,
    pub(crate) browser: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
