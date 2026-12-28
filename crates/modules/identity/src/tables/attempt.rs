// SPDX-License-Identifier: Apache-2.0
//! A way to another server somebody went and has not come back from.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

/// What somebody wants there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Purpose {
    #[sea_orm(string_value = "sign_in")]
    SignIn,
    #[sea_orm(string_value = "connect")]
    Connect,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "identity_attempts")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    /// A keyed hash of the state the browser carries there and back.
    #[sea_orm(unique)]
    pub(crate) state_digest: Vec<u8>,
    pub(crate) provider: String,
    pub(crate) purpose: Purpose,
    /// Who connects, with the session they began in. Empty for a sign-in; the session is empty once it ended, so the
    /// return of the provider is refused.
    pub(crate) person_id: Option<Uuid>,
    pub(crate) session_id: Option<Uuid>,
    /// Sealed, as the nonce. Empty where the provider does not use it.
    pub(crate) proof_key: Option<Vec<u8>>,
    pub(crate) nonce: Option<Vec<u8>>,
    pub(crate) return_to: String,
    pub(crate) error_to: Option<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
