// SPDX-License-Identifier: Apache-2.0
//! The closed lists of values the tables keep, each as its text in the database and in the answers.

use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// What came of reading a page.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "kebab-case")]
#[schema(as = PageReadingState)]
pub(crate) enum PageState {
    /// The page answered.
    #[sea_orm(string_value = "found")]
    Found,
    /// The site says there is no such page any more.
    #[sea_orm(string_value = "gone")]
    Gone,
    /// The page could not be read: it did not answer, leads to another site, or is no `https` address.
    #[sea_orm(string_value = "unreadable")]
    Unreadable,
}

/// What a person decided about a prospect.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    EnumIter,
    DeriveActiveEnum,
    Serialize,
    Deserialize,
    ToSchema,
)]
#[sea_orm(rs_type = "String", db_type = "Text")]
#[serde(rename_all = "kebab-case")]
#[schema(as = ProspectState)]
pub(crate) enum ProspectState {
    /// Nobody decided yet.
    #[sea_orm(string_value = "open")]
    Open,
    /// Worth a pitch.
    #[sea_orm(string_value = "shortlisted")]
    Shortlisted,
    /// Not wanted, with the reason beside it.
    #[sea_orm(string_value = "skipped")]
    Skipped,
}
