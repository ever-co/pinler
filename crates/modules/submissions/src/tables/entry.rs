// SPDX-License-Identifier: Apache-2.0
//! An entry for one destination: the change a person approves, where it stands, and where it went.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::{Route, State};

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_entries")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) destination_id: String,
    pub(crate) destination_revision: i32,
    pub(crate) profile_revision: i32,
    pub(crate) state: State,
    pub(crate) route: Option<Route>,
    pub(crate) section: Option<String>,
    /// The line, description or summary the person wrote instead of the generated one.
    pub(crate) entry_override: Option<String>,
    /// The description the person wrote for the destination's form instead of the profile's.
    pub(crate) description_override: Option<String>,
    /// The name of the destination's plan the person picked.
    pub(crate) plan: Option<String>,
    /// The prepared change, whole: its hash is made from it.
    pub(crate) change: Json,
    pub(crate) content_hash: String,
    pub(crate) problems: Json,
    /// The headings of the sections of the list.
    pub(crate) sections: Vec<String>,
    pub(crate) request_key: Option<String>,
    pub(crate) approved_hash: Option<String>,
    pub(crate) approved_at: Option<OffsetDateTime>,
    pub(crate) receipt_kind: Option<String>,
    pub(crate) receipt_url: Option<String>,
    pub(crate) receipt_number: Option<i64>,
    pub(crate) error: Option<String>,
    pub(crate) last_checked_at: Option<OffsetDateTime>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
