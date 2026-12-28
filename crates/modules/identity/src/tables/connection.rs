// SPDX-License-Identifier: Apache-2.0
//! An account at another server a person signs in with.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_connections")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) person_id: Uuid,
    /// The id of the provider, for example `ever-id`.
    pub(crate) provider: String,
    /// Who the person is there.
    pub(crate) subject: String,
    /// What the other server lets this one read.
    pub(crate) scope: Option<String>,
    /// Sealed, as the other two.
    pub(crate) access_token: Option<Vec<u8>>,
    pub(crate) refresh_token: Option<Vec<u8>>,
    pub(crate) id_token: Option<Vec<u8>>,
    pub(crate) access_ends_at: Option<OffsetDateTime>,
    pub(crate) refresh_ends_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
