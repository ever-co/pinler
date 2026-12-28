// SPDX-License-Identifier: Apache-2.0
//! A link in a mail that is good once.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

/// What a link is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum LinkWord {
    /// It proves an address.
    #[sea_orm(string_value = "proof")]
    Proof,
    /// It leads to a new password.
    #[sea_orm(string_value = "reset")]
    Reset,
    /// It signs in.
    #[sea_orm(string_value = "sign_in")]
    SignIn,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_links")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) kind: LinkWord,
    /// A keyed hash of the token in the link. The token itself is nowhere.
    #[sea_orm(unique)]
    pub(crate) token_digest: Vec<u8>,
    /// Empty for a link that signs in somebody who is not known yet.
    pub(crate) person_id: Option<Uuid>,
    /// Where the mail went, in lower case.
    pub(crate) email: String,
    pub(crate) return_to: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
    pub(crate) used_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
