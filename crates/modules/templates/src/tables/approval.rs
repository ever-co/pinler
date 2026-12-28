// SPDX-License-Identifier: Apache-2.0
//! A yes to a version, or the end of one. The database refuses the server every change of it, so taking a yes back is a
//! row of its own.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "templates_approvals")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) version_id: Uuid,
    /// Everything the yes stands for, and the fingerprint of that.
    pub(crate) covers: Json,
    pub(crate) fingerprint: String,
    pub(crate) by: Json,
    pub(crate) at: OffsetDateTime,
    /// Where it was brought over from, with file and day. Nothing for a yes somebody said here.
    pub(crate) source: Option<Json>,
    /// The yes this row takes back.
    pub(crate) withdraws: Option<Uuid>,
}

impl ActiveModelBehavior for ActiveModel {}
