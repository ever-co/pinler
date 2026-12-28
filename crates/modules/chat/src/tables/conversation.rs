// SPDX-License-Identifier: Apache-2.0
//! A conversation of one person with the model.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "chat_conversations")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) workspace_id: Uuid,
    /// Whose it is: `person:<id>`, `key:<id>`, `owner`, `operator` or `demo:<role>`. Nobody else reads it.
    pub(crate) owner: String,
    pub(crate) title: String,
    /// The project it was begun in, when there was one.
    pub(crate) project_id: Option<Uuid>,
    pub(crate) created_at: OffsetDateTime,
    pub(crate) updated_at: OffsetDateTime,
    /// Until when an answer is being written: one at a time. A server that stopped lets it lapse.
    pub(crate) writing_until: Option<OffsetDateTime>,
    /// When somebody asked the answer being written to stop.
    pub(crate) stop_asked_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
