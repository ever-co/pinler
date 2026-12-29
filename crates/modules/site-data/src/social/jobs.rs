// SPDX-License-Identifier: Apache-2.0
//! The daily clock never spends money. Each paid job first reserves a single page in
//! a transaction. A lost answer cannot trigger another paid attempt of the same job.
use ever_pinler_core::{
    async_trait,
    contract::{CallError, Failure},
    name::JobKind,
    scope::TenantScope,
};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob, RetrySchedule};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_social_source_api::{
    Kind, Network, PROFILE_UNAVAILABLE, Post, ReadAsk, Reading, SocialSource,
};
use time::{Duration, OffsetDateTime, macros::time};
use uuid::Uuid;

use super::{
    SOURCE, network,
    progress::{Page, Progress},
    store,
    tables::profile,
};

const DAILY: JobKind = JobKind::from_static("social-daily");
const REFRESH: JobKind = JobKind::from_static("social-refresh");
const PAGE: JobKind = JobKind::from_static("social-page");

pub(crate) fn declared() -> Vec<JobDecl<ModuleContext>> {
    vec![
        JobDecl::new(DAILY, Plan),
        JobDecl::new(REFRESH, Plan),
        JobDecl::new(PAGE, Collect)
            .spends_money()
            .retry(RetrySchedule::NEVER)
            .in_a_workspace(1),
    ]
}

fn scheduled(id: Uuid, at: OffsetDateTime) -> NewJob {
    NewJob::about(DAILY, id)
        .at(at)
        .key(format!("{id}:{}", at.date()))
}

fn tomorrow(id: Uuid, now: OffsetDateTime) -> NewJob {
    scheduled(
        id,
        (now.date() + Duration::DAY)
            .with_time(time!(06:00))
            .assume_utc(),
    )
}

pub(super) async fn start(
    cx: &ModuleContext,
    txn: &TenantTxn,
    a: &profile::Model,
) -> Result<(), DbErr> {
    let now = cx.now();
    let next = if a.last_attempt.is_some_and(|t| t.date() >= now.date()) {
        tomorrow(a.id, now)
    } else {
        scheduled(a.id, now)
    };
    cx.jobs().add(txn, next).await?;
    Ok(())
}

pub(super) async fn stop(cx: &ModuleContext, txn: &TenantTxn, id: Uuid) -> Result<(), DbErr> {
    for kind in [DAILY, REFRESH, PAGE] {
        cx.jobs().withdraw(txn, &kind, id).await?;
    }
    Ok(())
}

pub(crate) async fn resume(cx: &ModuleContext, txn: &TenantTxn) -> Result<(), DbErr> {
    for id in store::active_ids(txn).await? {
        cx.jobs().add(txn, scheduled(id, cx.now())).await?;
    }
    Ok(())
}

pub(super) async fn refresh(cx: &ModuleContext, txn: &TenantTxn, id: Uuid) -> Result<(), DbErr> {
    cx.jobs()
        .add(txn, NewJob::about(REFRESH, id).key(id.to_string()))
        .await?;
    Ok(())
}

pub(super) async fn due(cx: &ModuleContext, txn: &TenantTxn, project: Uuid) -> Result<u32, DbErr> {
    let today = cx.now().date();
    let mut queued = 0;
    for account in store::profiles(txn, project).await? {
        if account.paused || account.last_attempt.is_some_and(|at| at.date() >= today) {
            continue;
        }
        let job = NewJob::about(DAILY, account.id).key(format!("due:{}", account.id));
        if cx.jobs().add(txn, job).await?.is_some() {
            queued += 1;
        }
    }
    Ok(queued)
}

async fn more(cx: &ModuleContext, txn: &TenantTxn, id: Uuid, wait: Duration) -> Result<(), DbErr> {
    cx.jobs()
        .add(txn, NewJob::about(PAGE, id).at(cx.now() + wait))
        .await?;
    Ok(())
}

pub(crate) struct Plan;

#[async_trait]
impl JobHandler<ModuleContext> for Plan {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let scope = job.scope()?;
        let id = job.record()?;
        let txn = cx.txn(&scope).await?;
        let Some(mut account) = store::lock(&txn, id).await? else {
            return Ok(());
        };
        let now = cx.now();
        if job.kind == DAILY && !account.paused {
            cx.jobs().add(&txn, tomorrow(id, now)).await?;
        }
        let read_recently = account.last_attempt.is_some_and(|at| {
            if job.kind == REFRESH {
                now - at < Duration::HOUR
            } else {
                at.date() >= now.date()
            }
        });
        if !account.paused
            && !read_recently
            && store::daily_cents(&txn).await? > 0
            && let Some(n) = network(&account.network)
        {
            cx.jobs().withdraw(&txn, &PAGE, id).await?;
            let mut work = Progress::load(&account)?;
            work.begin(n);
            work.save(&mut account)?;
            account.updated_at = now;
            store::save(&txn, account).await?;
            more(cx, &txn, id, Duration::ZERO).await?;
        }
        txn.commit().await?;
        Ok(())
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        if job.kind == DAILY && !matches!(end, JobEnd::Cancelled) {
            let txn = cx.txn(&job.scope()?).await?;
            let id = job.record()?;
            if store::profile(&txn, id).await?.is_some_and(|a| !a.paused) {
                cx.jobs().add(&txn, tomorrow(id, cx.now())).await?;
            }
            txn.commit().await?;
        }
        Ok(())
    }
}

struct Ticket {
    network: Network,
    page: Page,
    ask: ReadAsk,
}

async fn claim(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: Uuid,
    flight: String,
    connected: bool,
) -> Result<Option<Ticket>, JobError> {
    let txn = cx.txn(scope).await?;
    let Some(mut account) = store::lock(&txn, id).await? else {
        return Ok(None);
    };
    let mut work = Progress::load(&account)?;
    if account.paused || work.flight.is_some() {
        return Ok(None);
    }
    let Some(n) = network(&account.network) else {
        return Ok(None);
    };
    let Some(page) = work.take(n) else {
        return Ok(None);
    };
    let now = cx.now();
    let cost = n.micros(page.kind);
    let refused = if !connected {
        Some("Connect the social data provider in settings.")
    } else if store::reserve(&txn, cx.ids(), now, cost).await? {
        None
    } else {
        Some("Collection stopped for today. Check the daily limit and provider balance.")
    };
    account.updated_at = now;
    if let Some(message) = refused {
        account.error = Some(message.to_owned());
        store::save(&txn, account).await?;
        txn.commit().await?;
        return Ok(None);
    }
    if page.kind == Kind::Profile && work.retries == 0 {
        account.last_attempt = Some(now);
        account.error = None;
    }
    work.flight = Some(flight);
    work.save(&mut account)?;
    let ask = ReadAsk {
        network: n,
        handle: account.handle.clone(),
        kind: page.kind,
        cursor: page.cursor.clone(),
    };
    store::save(&txn, account).await?;
    txn.commit().await?;
    Ok(Some(Ticket {
        network: n,
        page,
        ask,
    }))
}

async fn keep(
    cx: &ModuleContext,
    txn: &TenantTxn,
    account: &mut profile::Model,
    answer: Reading,
) -> Result<(), DbErr> {
    let now = cx.now();
    if let Some(snapshot) = answer.profile {
        account.name = snapshot.name;
        account.followers = snapshot.followers;
        account.last_success = Some(now);
        store::record(txn, cx.ids(), account, now).await?;
    }
    let earliest = now - Duration::days(90);
    for post in answer.posts {
        if (earliest..=now).contains(&post.published) {
            store::upsert(txn, cx.ids(), account, &post, None, now).await?;
        }
    }
    for reply in answer.replies {
        if (earliest..=now).contains(&reply.published) {
            let item = Post {
                url: format!("https://x.com/{}/status/{}", account.handle, reply.id),
                id: reply.id,
                published: reply.published,
                ..Post::default()
            };
            store::upsert(txn, cx.ids(), account, &item, Some(reply.thread), now).await?;
        }
    }
    Ok(())
}

async fn finish(
    cx: &ModuleContext,
    job: &Job,
    n: Network,
    page: Page,
    answer: Result<Reading, CallError>,
) -> Result<(), JobError> {
    let txn = cx.txn(&job.scope()?).await?;
    let id = job.record()?;
    let Some(mut account) = store::lock(&txn, id).await? else {
        return Ok(());
    };
    let mut work = Progress::load(&account)?;
    if work.flight.take() != Some(job.id.to_string()) {
        return Ok(());
    }
    let now = cx.now();
    account.updated_at = now;
    match answer {
        Ok(result) => {
            work.received(n, &page, &result, now);
            keep(cx, &txn, &mut account, result).await?;
            account.error = None;
            if work.has_work() {
                more(cx, &txn, id, Duration::ZERO).await?;
            }
        }
        Err(failed) if failed.kind == Failure::Retry && work.retries < 2 => {
            let delay = work.retry(page);
            more(cx, &txn, id, delay).await?;
        }
        Err(failed) => {
            if failed.kind == Failure::Halt || work.retries >= 2 {
                store::halt(&txn, now).await?;
            }
            if failed.code == PROFILE_UNAVAILABLE {
                account.paused = true;
                stop(cx, &txn, id).await?;
            }
            account.error = Some(
                failed
                    .person
                    .unwrap_or_else(|| "The provider could not read this account.".to_owned()),
            );
        }
    }
    work.save(&mut account)?;
    store::save(&txn, account).await?;
    txn.commit().await?;
    Ok(())
}

pub(crate) struct Collect;

#[async_trait]
impl JobHandler<ModuleContext> for Collect {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let scope = job.scope()?;
        let id = job.record()?;
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let call = cx.call(&workspace);
        let txn = cx.txn(&scope).await?;
        let Some(account) = store::profile(&txn, id).await? else {
            return Ok(());
        };
        txn.rollback().await?;
        let projects = cx
            .service::<dyn Projects>(&scope)
            .await
            .map_err(JobError::retry)?;
        if projects
            .find(&call, ProjectId::from(account.project_id))
            .await?
            .is_err()
        {
            return Ok(());
        }
        let source = cx
            .connected_as::<dyn SocialSource>(&scope, &SOURCE, None)
            .await
            .ok();
        let ticket = claim(cx, &scope, id, job.id.to_string(), source.is_some()).await?;
        if let (Some(ticket), Some(source)) = (ticket, source) {
            let answer = source.read(&call, ticket.ask).await;
            finish(cx, job, ticket.network, ticket.page, answer).await?;
        }
        Ok(())
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let txn = cx.txn(&job.scope()?).await?;
        if let Some(mut account) = store::lock(&txn, job.record()?).await? {
            let mut work = Progress::load(&account)?;
            if work.flight.take() == Some(job.id.to_string()) {
                work.save(&mut account)?;
                account.error = Some(
                    "The last request did not finish. Check the provider before refreshing."
                        .to_owned(),
                );
                account.updated_at = cx.now();
                store::save(&txn, account).await?;
            }
        }
        txn.commit().await?;
        Ok(())
    }
}
