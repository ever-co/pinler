// SPDX-License-Identifier: Apache-2.0
//! Projects that are separate clients, as those of an agency are. While they are, a complaint and a "never again" hold for
//! the project they came to. The switch loosens nothing that was noted before, and without it every entry holds for all.

use ever_pinler_core::actor::Actor;
use ever_pinler_db::DbErr;
use sea_orm::ActiveValue::Set;
use sea_orm::QuerySelect as _;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;

use super::DoNotWrite;
use crate::tables::kinds::By;
use crate::tables::{block, clients};

impl DoNotWrite<'_> {
    /// Whether the projects of the workspace are separate clients.
    pub(crate) async fn are_separate(&self) -> Result<bool, DbErr> {
        let workspace = self.txn.scope().workspace();
        let said = clients::Entity::find_by_id(workspace.uuid())
            .one(self.txn.conn())
            .await?;
        Ok(said.is_some_and(|said| said.separate))
    }

    /// Makes the projects separate clients, or one again. Says whether that is new.
    pub(crate) async fn say_separate(&self, separate: bool, by: Actor) -> Result<bool, DbErr> {
        if self.are_separate().await? == separate {
            return Ok(false);
        }
        if separate {
            // What was noted until now holds for all, also what came while they were separate the last time.
            block::Entity::update_many()
                .col_expr(block::Column::OnlyHere, Expr::value(false))
                .filter(
                    self.of_this_workspace()
                        .add(block::Column::OnlyHere.eq(true)),
                )
                .exec(self.txn.conn())
                .await?;
        }
        let said = clients::ActiveModel {
            workspace_id: Set(self.txn.scope().workspace().uuid()),
            separate: Set(separate),
            changed_by: Set(By(by)),
            changed_at: Set(self.cx.now()),
        };
        let again = OnConflict::column(clients::Column::WorkspaceId)
            .update_columns([
                clients::Column::Separate,
                clients::Column::ChangedBy,
                clients::Column::ChangedAt,
            ])
            .to_owned();
        clients::Entity::insert(said)
            .on_conflict(again)
            .exec_without_returning(self.txn.conn())
            .await?;
        Ok(true)
    }

    /// How many entries hold for one project alone, and would hold for all once the projects are no longer separate.
    pub(crate) async fn held_by_one(&self) -> Result<u64, DbErr> {
        use block::Column as C;
        if !self.are_separate().await? {
            return Ok(0);
        }
        let entries = block::Entity::find()
            .select_only()
            .columns([C::ProjectId, C::Mark, C::Reason])
            .filter(self.that_hold().add(C::OnlyHere.eq(true)))
            .group_by(C::ProjectId)
            .group_by(C::Mark)
            .group_by(C::Reason);
        entries.count(self.txn.conn()).await
    }
}
