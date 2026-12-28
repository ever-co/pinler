// SPDX-License-Identifier: Apache-2.0
//! What is left of somebody who was erased: a mark, the reason and the day. What they are found by stays, or the next list
//! from elsewhere would bring them back.

use ever_pinler_core::async_trait;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::{
    Erasing, ExportSink, ModuleContext, OnePerson, PersonPlan, PlanError,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::SelectStatement;
use sea_orm::{Condition, Iterable as _, QuerySelect as _, QueryTrait as _};

use super::DoNotWrite;
use super::marks::{Mark, Marks, Name, NoMarks};
use crate::tables::{BLOCKS, block, block_mark};

/// The people on the list, for an erase of one of them and for a copy of what is known about one.
pub(crate) struct PeopleOnTheList;

#[async_trait]
impl PersonPlan for PeopleOnTheList {
    async fn export_person(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        let about = DoNotWrite { cx, txn }.about(person).await;
        let columns = block::Column::iter().filter(|one| !matches!(one, block::Column::Mark));
        let rows = block::Entity::find()
            .select_only()
            .columns(columns)
            .filter(about.map_err(PlanError::new)?)
            .into_json()
            .all(txn.conn())
            .await?;
        for row in rows {
            sink.row(&BLOCKS, row).await?;
        }
        Ok(())
    }

    /// Takes the words about them out of every entry and lifts none. An erase in one project leaves the entries of the
    /// others as they are, and what was noted after somebody came back stays as well.
    async fn erase_person(
        &self,
        cx: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        let list = DoNotWrite { cx, txn };
        let about = list.about(person).await.map_err(PlanError::new)?;
        list.empty(about).await?;
        Ok(Erasing::Done)
    }
}

impl DoNotWrite<'_> {
    /// The entries about a person: the ones that name an id of theirs, and the ones that are found by an address they had.
    /// Nobody knows their addresses any more, but the marks of an entry about them stand beside the mark of their id.
    async fn about(&self, person: &OnePerson) -> Result<Condition, NoMarks> {
        let ids = person.ids.iter().map(|id| id.uuid());
        let mut about = Condition::any().add(block::Column::ContactId.is_in(ids));
        if let Some(marks) = Marks::find(self.cx, self.txn).await? {
            let ids = person.ids.iter().map(|id| Name::Contact(*id));
            let ids: Vec<Mark> = ids.flat_map(|id| marks.every(&id)).collect();
            let theirs = self.entries_with(block_mark::Column::Mark.is_in(ids));
            let every = self.marks_where(
                block_mark::Column::Mark,
                block_mark::Column::BlockId.in_subquery(theirs),
            );
            let every = self.entries_with(block_mark::Column::Mark.in_subquery(every));
            about = about.add(block::Column::Id.in_subquery(every));
        }
        let mut found = self.of_this_workspace().add(about);
        if let Some(project) = person.project {
            found = found.add(block::Column::ProjectId.eq(project.uuid()));
        }
        if let Some(before) = person.before {
            found = found.add(block::Column::NotedAt.lt(before));
        }
        Ok(found)
    }

    /// The ids of the entries whose marks match.
    pub(super) fn entries_with(&self, matches: Expr) -> SelectStatement {
        self.marks_where(block_mark::Column::BlockId, matches)
    }

    fn marks_where(&self, column: block_mark::Column, matches: Expr) -> SelectStatement {
        block_mark::Entity::find()
            .select_only()
            .column(column)
            .filter(block_mark::Column::WorkspaceId.eq(self.txn.scope().workspace().uuid()))
            .filter(matches)
            .into_query()
    }

    /// Takes every word about a person out of these entries.
    pub(super) async fn empty(&self, which: Condition) -> Result<(), DbErr> {
        use block::Column as C;
        block::Entity::update_many()
            .col_expr(C::Shown, Expr::value(None::<String>))
            .col_expr(C::Others, Expr::value(Vec::<String>::new()))
            .col_expr(C::ContactId, Expr::value(None::<Uuid>))
            .col_expr(C::Note, Expr::value(None::<String>))
            .col_expr(C::LiftedWhy, Expr::value(None::<String>))
            .filter(self.of_this_workspace().add(which))
            .exec(self.txn.conn())
            .await
            .map(drop)
    }
}
