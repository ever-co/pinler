// SPDX-License-Identifier: Apache-2.0
//! The password of a person, as a hash with its salt and its cost.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_passwords")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    #[sea_orm(unique)]
    pub(crate) person_id: Uuid,
    /// In the form of the password hashing competition, which begins with the name of the method.
    pub(crate) hash: String,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
