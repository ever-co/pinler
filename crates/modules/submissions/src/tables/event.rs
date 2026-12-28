// SPDX-License-Identifier: Apache-2.0
//! What happened to an entry. The members a reader asks for have their columns; the rest of the old detail stays JSON.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::State;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, DeriveEntityModel)]
#[sea_orm(table_name = "submissions_events")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) submission_id: Uuid,
    pub(crate) kind: String,
    pub(crate) state: State,
    pub(crate) from_state: Option<State>,
    pub(crate) reason: Option<String>,
    pub(crate) url: Option<String>,
    /// The link a listing page gives the product, or none when the page gives none.
    pub(crate) link: Option<Json>,
    /// The page was read for a link: tells "no link" from "never read".
    pub(crate) link_read: bool,
    pub(crate) indexable: Option<bool>,
    /// The lists the file links to, empty when it links to none, none when no list was read.
    pub(crate) linked_lists: Option<Vec<String>>,
    /// The rest of the detail.
    pub(crate) detail: Json,
    pub(crate) created_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
