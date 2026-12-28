// SPDX-License-Identifier: Apache-2.0
//! The fields a project has of its own. The values people have in them are facts.

use sea_orm::FromJsonQueryResult;
use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use super::kinds::ValueKind;

/// What somebody can choose from, in the order it is shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, FromJsonQueryResult)]
pub(crate) struct Choices(pub(crate) Vec<String>);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_fields")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    /// The name a value is kept under.
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) key: String,
    /// What people read.
    pub(crate) label: String,
    pub(crate) kind: ValueKind,
    /// Empty unless it is a choice.
    pub(crate) choices: Choices,
    /// Its place in the list, from 1, and none for a field that was removed. No two have the same one, so a project never
    /// has more than there are places, also when two add one at the same moment.
    pub(crate) position: Option<i32>,
    /// Since when it is no longer there. Its values stay for a while, and then they go with it.
    pub(crate) removed_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

impl Model {
    pub(crate) const fn is_there(&self) -> bool {
        self.removed_at.is_none()
    }
}
