// SPDX-License-Identifier: Apache-2.0
//! Whoever was merged goes with everybody they are one with, and nothing brings the other one back. So whoever wants to
//! erase somebody is told before: undo the merge first, or both go.

use std::collections::BTreeSet;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_people_api::ContactId;
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _};
use time::OffsetDateTime;

use crate::same::undo::UNDO;
use crate::tables::kinds::Subject;
use crate::tables::merge::{self, Column as M};
use crate::tables::{self, person};

/// Two an erase would take although they can still be made two again.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StillTwo {
    pub(crate) project: ProjectId,
    /// The merge to take back.
    pub(crate) merge: Uuid,
    pub(crate) stays: person::Model,
    pub(crate) goes: person::Model,
    pub(crate) until: OffsetDateTime,
}

/// The merges that can still be taken back among everybody an erase would take, the latest first. A later one has to be
/// taken back before an earlier one, so this is their order too.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the operation that erases somebody asks it before it does"
    )
)]
pub(crate) async fn still_two(
    txn: &Txn,
    workspace: WorkspaceId,
    contact: ContactId,
    project: Option<ProjectId>,
    now: OffsetDateTime,
) -> Result<Vec<StillTwo>, DbErr> {
    let rows = whoever_goes(txn, workspace, contact, project).await?;
    let projects: BTreeSet<Uuid> = rows.iter().map(|row| row.project_id).collect();
    let mut found = Vec::new();
    for project in projects {
        let here = || rows.iter().filter(|row| row.project_id == project);
        let ids = || here().map(|row| row.contact_id);
        let theirs = Condition::any()
            .add(M::Stays.is_in(ids()))
            .add(M::Goes.is_in(ids()));
        let merges = merge::Entity::find()
            .filter(M::WorkspaceId.eq(workspace.uuid()))
            .filter(M::ProjectId.eq(project))
            .filter(M::Subject.eq(Subject::Person))
            .filter(theirs)
            .filter(M::UndoneAt.is_null())
            .filter(M::Gave.is_not_null())
            .filter(M::At.gte(now - UNDO))
            .order_by_desc(M::Id)
            .all(txn.conn())
            .await?;
        let of = |id: Uuid| here().find(|row| row.contact_id == id).cloned();
        found.extend(merges.into_iter().filter_map(|one| {
            Some(StillTwo {
                project: ProjectId(project),
                merge: one.id,
                stays: of(one.stays)?,
                goes: of(one.goes)?,
                until: one.at + UNDO,
            })
        }));
    }
    Ok(found)
}

/// Every row an erase of somebody would take: in one project those of the person their id leads to, and in the whole
/// workspace from each id to the next one.
async fn whoever_goes(
    txn: &Txn,
    workspace: WorkspaceId,
    contact: ContactId,
    project: Option<ProjectId>,
) -> Result<Vec<person::Model>, DbErr> {
    let mut known = BTreeSet::from([contact.uuid()]);
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    while let Some(id) = known.pop_first() {
        seen.insert(id);
        let mut here = tables::everywhere(txn, workspace, id).await?;
        here.retain(|row| project.is_none_or(|project| row.project_id == project.uuid()));
        let theirs = tables::ids_of(txn, id, &here).await?;
        known.extend(theirs.difference(&seen));
        rows.extend(here);
    }
    Ok(rows)
}
