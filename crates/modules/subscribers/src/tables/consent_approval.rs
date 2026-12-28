// SPDX-License-Identifier: Apache-2.0
//! A yes of a person to a text others read, or the end of one. The database refuses the server every change of it, so
//! taking a yes back is a row of its own. A text nobody said yes to is shown to nobody.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_consent_approvals")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) text_id: Uuid,
    pub(crate) by: Json,
    pub(crate) at: OffsetDateTime,
    /// The yes this row takes back.
    pub(crate) withdraws: Option<Uuid>,
}

impl ActiveModelBehavior for ActiveModel {}
