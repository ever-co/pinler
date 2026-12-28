// SPDX-License-Identifier: Apache-2.0
//! The events a project sends to its webhooks, in the database: queued with the change they are about, and what a person
//! sees of each.

use ever_pinler_core::name::JobKind;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::NewJob;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder as _, QuerySelect as _, Select};
use time::OffsetDateTime;

use crate::articles::titles;
use crate::headlines::Page;
use crate::tables::kinds::{ArticleEvent, SendState};
use crate::tables::{delivery, webhook};
use crate::webhooks::{all as webhooks, find as find_webhook};

/// The kind of the job that sends one.
pub(crate) const DELIVER: JobKind = JobKind::from_static("deliver");

/// What happened to an article, and to which version.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Happened {
    pub(crate) article: Uuid,
    pub(crate) event: ArticleEvent,
    pub(crate) revision: i32,
}

/// Every webhook of the project that is on hears about it, in the same transaction as the change.
pub(crate) async fn tell(
    cx: &ModuleContext,
    txn: &TenantTxn,
    project: ProjectId,
    happened: Happened,
) -> Result<(), DbErr> {
    let now = cx.now();
    let listening = webhooks(txn, project).await?.into_iter();
    for webhook in listening.filter(|webhook| webhook.enabled) {
        let row = delivery::ActiveModel {
            id: Set(cx.ids().next()),
            workspace_id: Set(txn.scope().workspace().uuid()),
            project_id: Set(project.uuid()),
            webhook_id: Set(webhook.id),
            article_id: Set(happened.article),
            event: Set(happened.event),
            revision: Set(happened.revision),
            state: Set(SendState::Queued),
            attempts: Set(0),
            available_at: Set(now),
            response_status: Set(None),
            error: Set(None),
            delivered_at: Set(None),
            created_at: Set(now),
            updated_at: Set(now),
        };
        let queued = row.insert(txn.conn()).await?;
        let job = NewJob::about(DELIVER, queued.id);
        cx.jobs().add(txn, job).await?;
    }
    Ok(())
}

fn of_workspace(txn: &TenantTxn) -> Select<delivery::Entity> {
    let workspace = txn.scope().workspace().uuid();
    delivery::Entity::find().filter(delivery::Column::WorkspaceId.eq(workspace))
}

/// One delivery.
pub(crate) async fn by_id(txn: &TenantTxn, id: Uuid) -> Result<Option<delivery::Model>, DbErr> {
    let found = of_workspace(txn).filter(delivery::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// A delivery with the title its article has today.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    pub(crate) delivery: delivery::Model,
    pub(crate) title: String,
}

/// The deliveries of a webhook, the newest first.
pub(crate) async fn list(txn: &TenantTxn, webhook: Uuid, page: Page) -> Result<Vec<Listed>, DbErr> {
    let rows = of_workspace(txn)
        .filter(delivery::Column::WebhookId.eq(webhook))
        .order_by_desc(delivery::Column::CreatedAt)
        .order_by_desc(delivery::Column::Id)
        .limit(page.limit)
        .offset(page.offset)
        .all(txn.conn())
        .await?;
    with_titles(txn, rows).await
}

async fn with_titles(txn: &TenantTxn, rows: Vec<delivery::Model>) -> Result<Vec<Listed>, DbErr> {
    let titles = titles(txn, rows.iter().map(|row| row.article_id)).await?;
    let listed = rows.into_iter().filter_map(|delivery| {
        let title = titles.get(&delivery.article_id)?.clone();
        Some(Listed { delivery, title })
    });
    Ok(listed.collect())
}

/// A delivery of a project whose webhook nobody removed, with that webhook.
pub(crate) async fn find(
    txn: &TenantTxn,
    project: ProjectId,
    id: Uuid,
) -> Result<Option<(Listed, webhook::Model)>, DbErr> {
    let found = of_workspace(txn)
        .filter(delivery::Column::ProjectId.eq(project.uuid()))
        .filter(delivery::Column::Id.eq(id));
    let Some(row) = found.one(txn.conn()).await? else {
        return Ok(None);
    };
    let webhook = find_webhook(txn, project, row.webhook_id).await?;
    let listed = with_titles(txn, vec![row]).await?.pop();
    Ok(listed.zip(webhook))
}

/// Queues a delivery once more, with a fresh set of tries. A try that still waits for its time gives way to the new one.
/// None: the delivery changed since it was read.
pub(crate) async fn send_again(
    cx: &ModuleContext,
    txn: &TenantTxn,
    read: &delivery::Model,
) -> Result<Option<delivery::Model>, DbErr> {
    let now = cx.now();
    let values = delivery::ActiveModel {
        state: Set(SendState::Queued),
        attempts: Set(0),
        available_at: Set(now),
        response_status: Set(None),
        error: Set(None),
        delivered_at: Set(None),
        updated_at: Set(now),
        ..Default::default()
    };
    let update = delivery::Entity::update_many()
        .set(values)
        .filter(delivery::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(delivery::Column::Id.eq(read.id))
        .filter(delivery::Column::State.eq(read.state))
        .filter(delivery::Column::Attempts.eq(read.attempts));
    if update.exec(txn.conn()).await?.rows_affected == 0 {
        return Ok(None);
    }
    cx.jobs().withdraw(txn, &DELIVER, read.id).await?;
    cx.jobs().add(txn, NewJob::about(DELIVER, read.id)).await?;
    by_id(txn, read.id).await
}

/// Takes a delivery to work for one try and answers it. None: another job has it, or it needs no more tries.
///
/// A server that stopped in the middle leaves it sending. The next try of the job has a higher number, takes it over
/// and sends the same id, so the site can tell the repeat.
pub(crate) async fn begin(
    txn: &TenantTxn,
    id: Uuid,
    attempt: i32,
    until: OffsetDateTime,
    now: OffsetDateTime,
) -> Result<Option<delivery::Model>, DbErr> {
    let values = delivery::ActiveModel {
        state: Set(SendState::Sending),
        attempts: Set(attempt),
        available_at: Set(until),
        updated_at: Set(now),
        ..Default::default()
    };
    let update = delivery::Entity::update_many()
        .set(values)
        .filter(delivery::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(delivery::Column::Id.eq(id))
        .filter(delivery::Column::State.is_in([SendState::Queued, SendState::Sending]))
        .filter(delivery::Column::Attempts.lt(attempt));
    if update.exec(txn.conn()).await?.rows_affected == 0 {
        return Ok(None);
    }
    by_id(txn, id).await
}

/// How a try ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    Delivered,
    /// Nobody tries again by themselves.
    Failed(String),
    /// The next try is due then.
    Later(String, OffsetDateTime),
}

/// Writes down how a try ended. It applies only while the delivery is still at that try.
pub(crate) async fn end(
    txn: &TenantTxn,
    delivery: &delivery::Model,
    status: Option<u16>,
    outcome: Outcome,
    now: OffsetDateTime,
) -> Result<(), DbErr> {
    let mut values = delivery::ActiveModel {
        response_status: Set(status.map(i32::from)),
        updated_at: Set(now),
        ..Default::default()
    };
    match outcome {
        Outcome::Delivered => {
            values.state = Set(SendState::Delivered);
            values.error = Set(None);
            values.delivered_at = Set(Some(now));
        }
        Outcome::Failed(sentence) => {
            values.state = Set(SendState::Failed);
            values.error = Set(Some(sentence));
        }
        Outcome::Later(sentence, at) => {
            values.state = Set(SendState::Queued);
            values.error = Set(Some(sentence));
            values.available_at = Set(at);
        }
    }
    let update = delivery::Entity::update_many()
        .set(values)
        .filter(delivery::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(delivery::Column::Id.eq(delivery.id))
        .filter(delivery::Column::State.is_in([SendState::Queued, SendState::Sending]))
        .filter(delivery::Column::Attempts.eq(delivery.attempts));
    update.exec(txn.conn()).await.map(drop)
}
