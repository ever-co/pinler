// SPDX-License-Identifier: Apache-2.0
//! The last reading of a page answers cited: what it said of the product and its competitors.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::PageState;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_page_checks")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    /// SHA-256 hex of the address without the part after `#`.
    pub(crate) page_id: String,
    pub(crate) url: String,
    pub(crate) state: PageState,
    pub(crate) links_product: bool,
    pub(crate) mentions_product: bool,
    pub(crate) competitors_linked: Vec<String>,
    pub(crate) competitors_mentioned: Vec<String>,
    pub(crate) checked_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
