// SPDX-License-Identifier: Apache-2.0
//! Two people or two companies of a project that look like one. A row holds their ids and why, and nothing of what was
//! compared.

use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::kinds::Subject;
use super::source::By;

/// What two have in common, so that they look like one, in the order in which a person reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Reason {
    /// Their addresses lead to one mailbox: ines@example.com and ines+news@example.com.
    Mailbox,
    /// They have the same login at the same place.
    Login,
    /// The same page is about them.
    Page,
    /// They have the same name and work at the same company.
    NameAndCompany,
    /// They have the same phone number and the same family name.
    PhoneAndFamilyName,
    /// Two companies have the same name.
    Name,
}

impl Reason {
    /// Whether it says that they are one, and not only that they may be.
    pub(crate) const fn is_sure(self) -> bool {
        matches!(self, Self::Mailbox | Self::Login | Self::Page)
    }
}

/// Every reason for a pair, as a column keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Reasons(pub(crate) Vec<Reason>);

/// What became of a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum PairState {
    /// Nobody decided yet.
    #[sea_orm(string_value = "open")]
    Open,
    /// Somebody said that they are two. Nobody is asked again.
    #[sea_orm(string_value = "different")]
    Different,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_duplicates")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) subject: Subject,
    /// The smaller of the two ids, so a pair is there once.
    #[sea_orm(column_name = "first_id")]
    pub(crate) one: Uuid,
    #[sea_orm(column_name = "second_id")]
    pub(crate) other: Uuid,
    pub(crate) reasons: Reasons,
    pub(crate) sure: bool,
    pub(crate) state: PairState,
    pub(crate) found_at: OffsetDateTime,
    pub(crate) decided_by: Option<By>,
    pub(crate) decided_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
