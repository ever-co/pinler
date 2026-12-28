// SPDX-License-Identifier: Apache-2.0
//! Somebody this installation knows: with an account, or a visitor without one.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

/// How somebody is known here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Kind {
    /// They sign in.
    #[sea_orm(string_value = "account")]
    Account,
    /// They started without an account, and end with their workspace.
    #[sea_orm(string_value = "visitor")]
    Visitor,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_people")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) kind: Kind,
    pub(crate) name: String,
    /// In lower case. A visitor has none.
    #[sea_orm(unique)]
    pub(crate) email: Option<String>,
    /// Whether the person has shown that the address is theirs.
    pub(crate) email_proven: bool,
    pub(crate) picture: Option<String>,
    /// Empty until their workspace is made, and once it is gone.
    #[sea_orm(unique)]
    pub(crate) personal_workspace_id: Option<Uuid>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
