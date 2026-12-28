// SPDX-License-Identifier: Apache-2.0
//! The pages where a press release went live, as the person found them, with what their last read showed.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::PickupState;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_press_pickups")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) release_id: Uuid,
    /// The host of the page, without `www.`, in small letters.
    pub(crate) site: String,
    pub(crate) url: String,
    pub(crate) state: PickupState,
    /// The page's first link to the product, as written.
    pub(crate) link_href: Option<String>,
    /// The rel words of that link, separated by spaces.
    pub(crate) link_rel: Option<String>,
    pub(crate) indexable: Option<bool>,
    pub(crate) checked_at: OffsetDateTime,
    pub(crate) added_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
