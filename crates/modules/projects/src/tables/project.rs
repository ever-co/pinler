// SPDX-License-Identifier: Apache-2.0
//! A site a workspace works on.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "projects_projects")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) name: String,
    /// The host name of the site, in lower case.
    pub(crate) domain: String,
    pub(crate) market: String,
    pub(crate) language: String,
    pub(crate) created_at: OffsetDateTime,
    /// The name somebody chose from the IANA list. None: it goes by UTC.
    pub(crate) time_zone: Option<String>,
}

impl ActiveModelBehavior for ActiveModel {}
