// SPDX-License-Identifier: Apache-2.0
//! The buyer questions of a project and the competitors their answers are read against, saved whole.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "mentions_question_sets")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) project_id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Rises by one with every save that changes something.
    pub(crate) revision: i32,
    pub(crate) questions: Vec<String>,
    /// Sites as hosts without `www.`.
    pub(crate) competitors: Vec<String>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
}

impl ActiveModelBehavior for ActiveModel {}
