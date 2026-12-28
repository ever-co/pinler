// SPDX-License-Identifier: Apache-2.0
//! A key with which the server of one site signs people up, and does nothing else.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::Environment;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "subscribers_signup_keys")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) name: String,
    /// How it begins, so that a person knows which one they look at.
    pub(crate) prefix: String,
    pub(crate) environment: Environment,
    /// Whether it may subscribe the signed-in user of an app with their own verified address, without a mail.
    pub(crate) own_addresses: bool,
    /// The origins whose browsers may use it. None: only servers do.
    pub(crate) allowed_origins: Vec<String>,
    /// The tags everybody gets who comes with it.
    pub(crate) default_tags: Vec<String>,
    /// Which field of the site is which field here, by the name it has there.
    pub(crate) fields: Json,
    pub(crate) created_by: Json,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) ends_at: Option<OffsetDateTime>,
    pub(crate) revoked_by: Option<Json>,
    pub(crate) revoked_at: Option<OffsetDateTime>,
    pub(crate) last_used_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
