// SPDX-License-Identifier: Apache-2.0
//! What people of the project write down about somebody. Other modules never read it.

use sea_orm::entity::prelude::*;
use time::OffsetDateTime;

use super::kinds::Subject;
use super::source::By;

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "people_notes")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) workspace_id: Uuid,
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) project_id: Uuid,
    pub(crate) subject: Subject,
    /// The id of the person or the company it was written about. Whoever is merged takes it along by their id.
    pub(crate) subject_id: Uuid,
    pub(crate) text: String,
    pub(crate) written_by: By,
    pub(crate) written_at: OffsetDateTime,
    /// When its text was changed, and not who did.
    pub(crate) changed_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}
