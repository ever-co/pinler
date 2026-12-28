// SPDX-License-Identifier: Apache-2.0
//! A key a person made for another program. What a request carries is compared with the table of digests.

use ever_pinler_workspaces_api::KeyScope;
use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

/// What a key may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum ScopeWord {
    #[sea_orm(string_value = "read")]
    Read,
    #[sea_orm(string_value = "research")]
    Research,
}

impl From<ScopeWord> for KeyScope {
    fn from(word: ScopeWord) -> Self {
        match word {
            ScopeWord::Read => Self::Read,
            ScopeWord::Research => Self::Research,
        }
    }
}

impl From<KeyScope> for ScopeWord {
    fn from(scope: KeyScope) -> Self {
        match scope {
            KeyScope::Read => Self::Read,
            KeyScope::Research => Self::Research,
        }
    }
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "workspaces_integration_keys")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    /// The workspace that was the person's own when they made it.
    pub(crate) workspace_id: Uuid,
    pub(crate) person_id: Uuid,
    pub(crate) name: String,
    pub(crate) scope: ScopeWord,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: OffsetDateTime,
    /// The first time somebody revoked it.
    pub(crate) revoked_at: Option<OffsetDateTime>,
    /// The owner who let it approve. None: it may not.
    pub(crate) approval_by: Option<Uuid>,
}

impl ActiveModelBehavior for ActiveModel {}
