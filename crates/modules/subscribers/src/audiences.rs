// SPDX-License-Identifier: Apache-2.0
//! The audiences of a project.

use ever_pinler_db::DbErr;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::{AudienceId, audience_not_found};
use sea_orm::entity::prelude::*;

use crate::tables::audience::{self, Column as C, Model};
use crate::work::{Halt, Work};

/// Every audience of a project, in no order.
pub(crate) async fn of_project(work: &Work<'_>, project: ProjectId) -> Result<Vec<Model>, DbErr> {
    audience::Entity::find()
        .filter(C::WorkspaceId.eq(work.workspace()))
        .filter(C::ProjectId.eq(project.uuid()))
        .all(work.txn.conn())
        .await
}

/// One audience of a project. That it belongs to another one is no other answer than that there is none.
pub(crate) async fn one(
    work: &Work<'_>,
    project: ProjectId,
    audience: AudienceId,
) -> Result<Model, Halt> {
    let found = audience::Entity::find()
        .filter(C::WorkspaceId.eq(work.workspace()))
        .filter(C::ProjectId.eq(project.uuid()))
        .filter(C::Id.eq(audience.uuid()))
        .one(work.txn.conn())
        .await?;
    found.ok_or_else(|| audience_not_found().into())
}
