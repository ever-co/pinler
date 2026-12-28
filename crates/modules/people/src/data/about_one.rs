// SPDX-License-Identifier: Apache-2.0
//! What this module holds about one person: it goes when they are erased, and it is given out when they ask for it.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::TableName;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::{
    Erasing, ExportSink, ModuleContext, OnePerson, PersonPlan, PlanError,
};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{ExprTrait as _, Func, Query, SelectStatement};
use sea_orm::{Condition, QueryTrait as _, Select};

use super::PeoplePlan;
use crate::leave;
use crate::tables::kinds::Subject;
use crate::tables::{
    DUPLICATES, FACTS, MERGES, NOTES, PERSONS, POSITIONS, RELATIONS, SOURCES, TAGGED, duplicate,
    fact, merge, note, person, position, relation, source, tagged,
};

#[async_trait]
impl PersonPlan for PeoplePlan {
    async fn export_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
        sink: &mut dyn ExportSink,
    ) -> Result<(), PlanError> {
        for (table, held) in held_about(txn.scope().workspace().uuid(), person) {
            let mut rows = Query::select();
            rows.expr_as(Func::cust("to_jsonb").arg(Expr::col("one")), "one")
                .from_subquery(held, "one");
            for row in txn.conn().query_all(&rows).await? {
                sink.row(&table, row.try_get("", "one")?).await?;
            }
        }
        Ok(())
    }

    /// The erase itself took everything already, in its own transaction.
    ///
    /// In one project they keep their id and can be there again before the host asks, so nothing is touched. In the whole
    /// workspace their ids are gone for good: what is found under one was written beside the erase by a request that knew
    /// them before.
    async fn erase_person(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<Erasing, PlanError> {
        if person.project.is_none() {
            for id in &person.ids {
                // Whoever erased them has read what may still carry the name. Nobody reads it here.
                leave::forget(txn, txn.scope().workspace(), id.uuid()).await?;
            }
        }
        Ok(Erasing::Done)
    }

    async fn is_back(
        &self,
        _: &ModuleContext,
        txn: &TenantTxn,
        person: &OnePerson,
    ) -> Result<bool, PlanError> {
        let Some(project) = person.project else {
            return Ok(false);
        };
        let theirs = there(txn.scope().workspace().uuid(), person, project.uuid());
        Ok(theirs.count(txn.conn()).await? > 0)
    }
}

/// The rows that say that somebody is in a project again. Theirs was gone with the erase, so one that stands there was
/// written after it. Whoever is removed is on the way out and does not count.
fn there(workspace: Uuid, one: &OnePerson, project: Uuid) -> Select<person::Entity> {
    person::Entity::find()
        .filter(person::Column::WorkspaceId.eq(workspace))
        .filter(person::Column::ProjectId.eq(project))
        .filter(person::Column::RemovedAt.is_null())
        .filter(person::Column::ContactId.is_in(one.ids.iter().map(|id| id.uuid())))
}

/// The rows about somebody, by table, also where another person names them. The mark of their address stays out: nobody can
/// read it.
fn held_about(workspace: Uuid, one: &OnePerson) -> [(TableName, SelectStatement); 9] {
    let ids = || one.ids.iter().map(|id| id.uuid());
    macro_rules! here {
        ($table:ident, $theirs:expr) => {
            $table::Entity::find()
                .filter($table::Column::WorkspaceId.eq(workspace))
                .filter(one.project.map_or_else(Condition::all, |project| {
                    Condition::all().add($table::Column::ProjectId.eq(project.uuid()))
                }))
                .filter($theirs)
                .into_query()
        };
        ($table:ident) => {
            here!(
                $table,
                $table::Column::Subject
                    .eq(Subject::Person)
                    .and($table::Column::SubjectId.is_in(ids()))
            )
        };
    }
    [
        (
            PERSONS,
            here!(person, person::Column::ContactId.is_in(ids())),
        ),
        (SOURCES, here!(source)),
        (TAGGED, here!(tagged)),
        (NOTES, here!(note)),
        (FACTS, here!(fact)),
        (
            POSITIONS,
            here!(position, position::Column::ContactId.is_in(ids())),
        ),
        (
            RELATIONS,
            here!(
                relation,
                relation::Column::ContactId
                    .is_in(ids())
                    .or(relation::Column::OtherId.is_in(ids()))
            ),
        ),
        (
            DUPLICATES,
            here!(
                duplicate,
                duplicate::Column::Subject.eq(Subject::Person).and(
                    duplicate::Column::One
                        .is_in(ids())
                        .or(duplicate::Column::Other.is_in(ids()))
                )
            ),
        ),
        (
            MERGES,
            here!(
                merge,
                merge::Column::Subject.eq(Subject::Person).and(
                    merge::Column::Stays
                        .is_in(ids())
                        .or(merge::Column::Goes.is_in(ids()))
                )
            ),
        ),
    ]
}
