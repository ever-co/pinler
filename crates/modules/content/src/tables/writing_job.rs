// SPDX-License-Identifier: Apache-2.0
//! One attempt of Pinler to write the article of a headline. Every attempt keeps its row, so what it cost stays known.

#![expect(
    clippy::struct_field_names,
    reason = "every entity is called Model, and this column names the model that was asked"
)]

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::AttemptState;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "content_writing_jobs")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) headline_id: Uuid,
    /// The key the caller made with the price, so a second request with it starts nothing.
    pub(crate) request_key: Option<String>,
    pub(crate) writer_id: String,
    pub(crate) state: AttemptState,
    /// What went wrong, for a person.
    pub(crate) error: Option<String>,
    pub(crate) article_id: Option<Uuid>,
    /// The model that answered.
    pub(crate) model: Option<String>,
    pub(crate) input_tokens: Option<i64>,
    pub(crate) output_tokens: Option<i64>,
    pub(crate) requested_at: OffsetDateTime,
    pub(crate) started_at: Option<OffsetDateTime>,
    pub(crate) finished_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
