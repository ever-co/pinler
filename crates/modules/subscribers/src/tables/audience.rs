// SPDX-License-Identifier: Apache-2.0
//! A list people join.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{Environment, OptIn, StoredPurpose};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_audiences")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    /// What public addresses call it. The table of routes keeps it apart from every other audience there is.
    pub(crate) public_id: String,
    /// What the project calls it in a command or a file.
    pub(crate) slug: String,
    pub(crate) name: String,
    /// The product it is about, where the project has several.
    pub(crate) product: Option<String>,
    pub(crate) purpose: StoredPurpose,
    pub(crate) environment: Environment,
    /// The language of whoever says none.
    pub(crate) language: String,
    pub(crate) opt_in: OptIn,
    /// Who chose that, and when. The page of the audience shows both.
    pub(crate) opt_in_by: Json,
    pub(crate) opt_in_at: OffsetDateTime,
    /// The sender of its mails. Nothing: the one the project uses.
    pub(crate) sender_id: Option<Uuid>,
    /// Whether everybody who joins gets one welcome.
    pub(crate) welcome: bool,
    /// Whether a site may show how many people are in it.
    pub(crate) public_count: bool,
    /// Since when nobody can join it any more.
    pub(crate) closed_at: Option<OffsetDateTime>,
    /// One more with every change, so that two people do not overwrite each other.
    pub(crate) revision: i32,
    pub(crate) created_by: Json,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) changed_by: Json,
    pub(crate) changed_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
