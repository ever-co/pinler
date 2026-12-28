// SPDX-License-Identifier: Apache-2.0
//! The agency reports as they are stored.
//!
//! Each question says whose rows it wants: those of the agency, or those the client gave. Only an open invitation lets
//! a client read further, to count the approvals of the report it was invited to.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::OnConflict;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use super::tables::link::Kind;
use super::tables::{approval, chosen, link, report};
use crate::reading::Page;

fn workspace_of(txn: &TenantTxn) -> Uuid {
    txn.scope().workspace().uuid()
}

pub(crate) async fn add_report(txn: &TenantTxn, report: report::Model) -> Result<(), DbErr> {
    let row = report::ActiveModel::from(report).reset_all();
    let written = report::Entity::insert(row).exec_without_returning(txn.conn());
    written.await.map(drop)
}

/// The report of the agency with this id.
fn of_agency(txn: &TenantTxn, id: Uuid) -> Select<report::Entity> {
    report::Entity::find()
        .filter(report::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(report::Column::Id.eq(id))
}

pub(crate) async fn report(txn: &TenantTxn, id: Uuid) -> Result<Option<report::Model>, DbErr> {
    of_agency(txn, id).one(txn.conn()).await
}

/// The report as it is now, held until the transaction ends, so two changes of its links take turns: the row is written
/// with what it holds.
pub(crate) async fn hold_report(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<report::Model>, DbErr> {
    let held = report::Entity::update_many()
        .col_expr(report::Column::Title, Expr::col(report::Column::Title))
        .filter(report::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(report::Column::ProjectId.eq(project))
        .filter(report::Column::Id.eq(id))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next())
}

/// The reports of a project, the newest first.
pub(crate) async fn reports(
    txn: &TenantTxn,
    project: Uuid,
    page: Page,
) -> Result<Vec<report::Model>, DbErr> {
    report::Entity::find()
        .filter(report::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(report::Column::ProjectId.eq(project))
        .order_by_desc(report::Column::CreatedAt)
        .order_by_asc(report::Column::Id)
        .limit(page.limit)
        .offset(page.offset)
        .all(txn.conn())
        .await
}

/// When the invitation and the link of each of these reports of the agency end.
pub(crate) async fn ends(
    txn: &TenantTxn,
    reports: &[report::Model],
) -> Result<BTreeMap<(Uuid, Kind), OffsetDateTime>, DbErr> {
    let ids = reports.iter().map(|report| report.id);
    let links = link::Entity::find()
        .filter(link::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(link::Column::ReportId.is_in(ids))
        .all(txn.conn())
        .await?;
    let ends = links.into_iter();
    Ok(ends
        .map(|link| ((link.report_id, link.kind), link.ends_at))
        .collect())
}

/// Puts a link in the place of the one of its kind.
pub(crate) async fn put_link(txn: &TenantTxn, link: link::Model) -> Result<(), DbErr> {
    let place = OnConflict::columns([link::Column::ReportId, link::Column::Kind])
        .update_columns([link::Column::Digest, link::Column::EndsAt])
        .to_owned();
    link::Entity::insert(link::ActiveModel::from(link).reset_all())
        .on_conflict(place)
        .exec_without_returning(txn.conn())
        .await
        .map(drop)
}

pub(crate) async fn remove_link(txn: &TenantTxn, report: Uuid, kind: Kind) -> Result<(), DbErr> {
    link::Entity::delete_many()
        .filter(link::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(link::Column::ReportId.eq(report))
        .filter(link::Column::Kind.eq(kind))
        .exec(txn.conn())
        .await
        .map(drop)
}

/// Whether the report of the agency has a link that still works.
pub(crate) async fn is_shared(
    txn: &TenantTxn,
    report: Uuid,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let link = link::Entity::find()
        .filter(link::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(link::Column::ReportId.eq(report))
        .filter(link::Column::Kind.eq(Kind::Share))
        .filter(link::Column::EndsAt.gt(now));
    Ok(link.one(txn.conn()).await?.is_some())
}

/// What a code or a token opens, read before anyone knows the workspace.
pub(crate) async fn opened(
    on: &impl ConnectionTrait,
    kind: Kind,
    digest: &str,
    now: OffsetDateTime,
) -> Result<Option<link::Model>, DbErr> {
    let asked = link::Entity::find().filter(is_open(kind, digest, now));
    asked.one(on).await
}

/// The invitation a code opens, held until the transaction ends: the row is written with what it holds. Every approval
/// of a report passes this row, so two at once take turns, and a code that was replaced meanwhile opens nothing.
pub(crate) async fn hold_invitation(
    txn: &TenantTxn,
    digest: &str,
    now: OffsetDateTime,
) -> Result<Option<link::Model>, DbErr> {
    let held = link::Entity::update_many()
        .col_expr(link::Column::EndsAt, Expr::col(link::Column::EndsAt))
        .filter(is_open(Kind::Invite, digest, now))
        .exec_with_returning(txn.conn())
        .await?;
    Ok(held.into_iter().next())
}

fn is_open(kind: Kind, digest: &str, now: OffsetDateTime) -> Condition {
    Condition::all()
        .add(link::Column::Digest.eq(digest))
        .add(link::Column::Kind.eq(kind))
        .add(link::Column::EndsAt.gt(now))
}

fn live() -> Select<approval::Entity> {
    approval::Entity::find()
        .filter(approval::Column::WithdrawnAt.is_null())
        .order_by_asc(approval::Column::ApprovedAt)
        .order_by_asc(approval::Column::Id)
}

/// Every approval of the report of an invitation that is not withdrawn, whoever gave it. Only for a caller whose
/// invitation is held.
pub(crate) async fn approvals_of(
    txn: &TenantTxn,
    invitation: &link::Model,
) -> Result<Vec<approval::Model>, DbErr> {
    let asked = live()
        .filter(approval::Column::ReportWorkspaceId.eq(invitation.workspace_id))
        .filter(approval::Column::ReportId.eq(invitation.report_id));
    asked.all(txn.conn()).await
}

/// The approvals of a report of the agency that are not withdrawn.
pub(crate) async fn received(txn: &TenantTxn, report: Uuid) -> Result<Vec<approval::Model>, DbErr> {
    live()
        .filter(approval::Column::ReportWorkspaceId.eq(workspace_of(txn)))
        .filter(approval::Column::ReportId.eq(report))
        .all(txn.conn())
        .await
}

/// The approvals a project of the client gave that are not withdrawn: a page of them, or only the one that is named.
pub(crate) async fn given(
    txn: &TenantTxn,
    project: Uuid,
    page: Page,
    only: Option<Uuid>,
) -> Result<Vec<approval::Model>, DbErr> {
    let of_project = live()
        .filter(approval::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(approval::Column::ProjectId.eq(project));
    let asked = match only {
        Some(id) => of_project.filter(approval::Column::Id.eq(id)),
        None => of_project.limit(page.limit).offset(page.offset),
    };
    asked.all(txn.conn()).await
}

pub(crate) async fn approve(txn: &TenantTxn, approval: approval::Model) -> Result<(), DbErr> {
    let row = approval::ActiveModel::from(approval).reset_all();
    let written = approval::Entity::insert(row).exec_without_returning(txn.conn());
    written.await.map(drop)
}

/// Ends an approval, also one another workspace gave for a project the client has now.
pub(crate) async fn end(
    txn: &TenantTxn,
    given: &approval::Model,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let ended = approval::Entity::update_many()
        .col_expr(approval::Column::WithdrawnAt, Expr::value(now))
        .filter(approval::Column::WorkspaceId.eq(given.workspace_id))
        .filter(approval::Column::Id.eq(given.id))
        .filter(approval::Column::WithdrawnAt.is_null());
    ended.exec(txn.conn()).await.map(drop)
}

/// Withdraws an approval of a project of the client. A second time keeps the first date. False when the project never
/// gave it.
pub(crate) async fn withdraw(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
    now: OffsetDateTime,
) -> Result<bool, DbErr> {
    let asked = approval::Entity::find()
        .filter(approval::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(approval::Column::ProjectId.eq(project))
        .filter(approval::Column::Id.eq(id));
    let Some(given) = asked.one(txn.conn()).await? else {
        return Ok(false);
    };
    end(txn, &given, now).await?;
    Ok(true)
}

/// The approvals the link of a report of the agency shows.
pub(crate) async fn chosen(txn: &TenantTxn, report: Uuid) -> Result<BTreeSet<Uuid>, DbErr> {
    let rows = chosen::Entity::find()
        .filter(chosen::Column::WorkspaceId.eq(workspace_of(txn)))
        .filter(chosen::Column::ReportId.eq(report))
        .all(txn.conn())
        .await?;
    Ok(rows.into_iter().map(|row| row.approval_id).collect())
}

/// Keeps which approvals the link of a report shows, in the place of those the last one showed.
pub(crate) async fn choose(
    txn: &TenantTxn,
    report: Uuid,
    approvals: &BTreeSet<Uuid>,
) -> Result<(), DbErr> {
    let workspace = workspace_of(txn);
    chosen::Entity::delete_many()
        .filter(chosen::Column::WorkspaceId.eq(workspace))
        .filter(chosen::Column::ReportId.eq(report))
        .exec(txn.conn())
        .await?;
    if approvals.is_empty() {
        return Ok(());
    }
    let rows = approvals.iter().map(|approval| chosen::Model {
        workspace_id: workspace,
        report_id: report,
        approval_id: *approval,
    });
    let rows = rows.map(|row| chosen::ActiveModel::from(row).reset_all());
    let written = chosen::Entity::insert_many(rows).exec_without_returning(txn.conn());
    written.await.map(drop)
}
