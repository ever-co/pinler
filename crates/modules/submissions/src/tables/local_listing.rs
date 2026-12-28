// SPDX-License-Identifier: Apache-2.0
//! The listings of a project's business on local directories, one a site, with what their page showed when it was read.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::ListingCheck;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_local_listings")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    /// The host of the listing, without `www.`, in small letters.
    pub(crate) site: String,
    pub(crate) url: String,
    pub(crate) state: ListingCheck,
    /// Whether the page showed the name, the address and the phone number; null until it was read.
    pub(crate) name_seen: Option<bool>,
    pub(crate) address_seen: Option<bool>,
    pub(crate) phone_seen: Option<bool>,
    pub(crate) checked_at: Option<OffsetDateTime>,
    pub(crate) added_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
