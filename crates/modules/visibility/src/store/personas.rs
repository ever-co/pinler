// SPDX-License-Identifier: Apache-2.0
//! The personas of a project: the buyers its prompts can be asked as.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::QueryOrder;
use sea_orm::entity::prelude::*;

use crate::domain::personas::Persona;
use crate::store::engines::Writer;
use crate::tables::setup::persona;

impl Writer<'_> {
    /// Adds a persona to the project.
    pub(crate) async fn add_persona(&self, written: Persona) -> Result<persona::Model, DbErr> {
        let row = persona::ActiveModel {
            id: Set(self.ids.next()),
            workspace_id: Set(self.txn.scope().workspace().uuid()),
            project_id: Set(self.project),
            name: Set(written.name),
            role: Set(written.traits.role),
            need: Set(written.traits.need),
            budget: Set(written.traits.budget),
            place: Set(written.traits.place),
            created_at: Set(self.now),
            updated_at: Set(self.now),
        };
        row.insert(self.txn.conn()).await
    }

    /// Writes a persona of the project anew. `None` when the project has no such persona.
    pub(crate) async fn change_persona(
        &self,
        id: Uuid,
        written: Persona,
    ) -> Result<Option<persona::Model>, DbErr> {
        let found = persona::Entity::find_by_id(id)
            .filter(persona::Column::ProjectId.eq(self.project))
            .one(self.txn.conn())
            .await?;
        let Some(found) = found else {
            return Ok(None);
        };
        let mut row = persona::ActiveModel::from(found);
        row.name = Set(written.name);
        row.role = Set(written.traits.role);
        row.need = Set(written.traits.need);
        row.budget = Set(written.traits.budget);
        row.place = Set(written.traits.place);
        row.updated_at = Set(self.now);
        row.update(self.txn.conn()).await.map(Some)
    }
}

/// The personas of a project, the oldest first.
pub(crate) async fn personas_of(
    txn: &TenantTxn,
    project: Uuid,
) -> Result<Vec<persona::Model>, DbErr> {
    persona::Entity::find()
        .filter(persona::Column::ProjectId.eq(project))
        .order_by_asc(persona::Column::CreatedAt)
        .order_by_asc(persona::Column::Id)
        .all(txn.conn())
        .await
}
