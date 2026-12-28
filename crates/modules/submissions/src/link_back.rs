// SPDX-License-Identifier: Apache-2.0
//! The badge or link back many destinations want on the product's own site. The person names the page that carries it;
//! Pinler reads that page for a link to the destination, then once a day for as long as the link is there. The entry's
//! history keeps each change, and a link that went away is kept as a run of its own, which raises an alert.

use std::time::Duration as Longest;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_destination_api::Playbook;
use ever_pinler_destinations::handoff::{on_site, site_host};
use ever_pinler_destinations::listing::{PageState, ProductLink};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::outbound::Outbound;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_research_api::{RecordRun, Research, RunId};
use ever_pinler_research_data_api::{Observation, Observed};
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde_json::{Map, json};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::alert_kinds::LINK_BACK_MISSING;
use crate::catalogue::destinations;
use crate::entries::{Happened, record};
use crate::profiles;
use crate::read::pages;
use crate::summary::CLOSED;
use crate::tables::{entry, event};
use crate::terms::plan_named;

/// The kind of event that keeps what the page showed.
const KIND: &str = "link-back";
const CHECK: JobKind = JobKind::from_static("check-link-back");
/// How long after one reading of a page the next one comes.
const EVERY: Duration = Duration::days(1);
const LONGEST: Longest = Longest::from_secs(120);
/// The capability of the runs that keep a link that went away.
const LINK_BACK_CHECK: &str = "link-back-check";

/// The sentence of a destination that asks for no badge and no link.
pub(crate) const NOT_ASKED: &str = "This destination asks for no badge or link back.";
/// The sentence of a plan that needs none.
pub(crate) const NOT_ON_THIS_PLAN: &str = "The plan you picked needs no badge or link back. The destination asks for one only on its free route.";
/// The sentence of a product without a website.
pub(crate) const NO_WEBSITE: &str =
    "Save the website of the product first. The badge or link back stands there.";
/// The sentence of a page elsewhere.
pub(crate) const ELSEWHERE: &str = "Give a page of the product's own website, with https.";
/// What the log says when a reading fails.
const NOT_READ: &str = "A badge or link back could not be checked. It is tried again tomorrow.";

/// The job that reads the page of one entry again.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(CHECK, CheckLinkBack).limit(LONGEST)
}

/// What the page of the person showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// It links to the destination.
    Found,
    /// It is there and does not link to it.
    Missing,
    /// It is not there any more.
    Gone,
    /// It could not be read, so nobody can tell.
    Unreadable,
}

impl Shown {
    pub(crate) const WORDS: [&'static str; 4] = ["found", "missing", "gone", "unreadable"];

    pub(crate) const fn word(self) -> &'static str {
        match self {
            Self::Found => "found",
            Self::Missing => "missing",
            Self::Gone => "gone",
            Self::Unreadable => "unreadable",
        }
    }
}

/// One reading of the person's page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkBack {
    pub(crate) url: String,
    pub(crate) shown: Shown,
    pub(crate) link: Option<ProductLink>,
}

/// Whether the destination asks for a badge or a link back on the plan the person picked. A rule for the free route
/// alone does not hold for a plan that costs money.
pub(crate) fn is_asked(playbook: &Playbook, plan: Option<&str>) -> bool {
    let Some(backlink) = &playbook.backlink else {
        return false;
    };
    let picked = plan.and_then(|name| plan_named(playbook, name));
    let is_paid = picked.is_some_and(|plan| plan.price.is_some_and(|price| price > 0.0));
    match backlink.required.as_str() {
        "no" => false,
        "free-route" => !is_paid,
        _ => true,
    }
}

/// The page to read: the one the person names, else the one read last, else the website of the product.
pub(crate) fn page_to_read(
    named: Option<String>,
    last: Option<&event::Model>,
    website: Option<String>,
) -> Result<(String, String), Problem> {
    let conflict = |sentence: &str| Problem::conflict("submission_conflict", sentence);
    let website = website.ok_or_else(|| conflict(NO_WEBSITE))?;
    let read = last.and_then(|event| event.url.clone());
    // A page of an earlier website of the product is not its page any more.
    let read = read.filter(|url| on_site(url, &website));
    let url = named.or(read).unwrap_or_else(|| website.clone());
    if !on_site(&url, &website) {
        return Err(Problem::bad_request(ELSEWHERE));
    }
    Ok((url, website))
}

/// Reads the page for its first link to the destination.
pub(crate) async fn read(
    outbound: &dyn Outbound,
    url: String,
    website: &str,
    destination: &str,
) -> LinkBack {
    let host = site_host(destination).unwrap_or_default();
    let page = pages::page(outbound, &url, website, &[], &[host]).await;
    let link = page.link.flatten();
    let shown = match page.state {
        PageState::Found if link.is_some() => Shown::Found,
        PageState::Found => Shown::Missing,
        PageState::Gone => Shown::Gone,
        PageState::Unreadable => Shown::Unreadable,
    };
    LinkBack { url, shown, link }
}

/// The last reading the history of the entry keeps.
pub(crate) async fn last(txn: &TenantTxn, entry: Uuid) -> Result<Option<event::Model>, DbErr> {
    let query = event::Entity::find()
        .filter(event::Column::SubmissionId.eq(entry))
        .filter(event::Column::Kind.eq(KIND));
    let ordered = query
        .order_by_desc(event::Column::CreatedAt)
        .order_by_desc(event::Column::Id);
    ordered.one(txn.conn()).await
}

/// Whether the last reading showed the link.
fn was_found(last: Option<&event::Model>) -> bool {
    let reason = last.and_then(|event| event.reason.as_deref());
    reason == Some(Shown::Found.word())
}

/// Keeps a reading that says something new, and queues the next one while the link is there. A page that could not be
/// read leaves what is known alone.
pub(crate) async fn keep(
    cx: &ModuleContext,
    txn: &TenantTxn,
    row: &entry::Model,
    last: Option<&event::Model>,
    read: &LinkBack,
) -> Result<(), DbErr> {
    let known = was_found(last) && read.shown == Shown::Unreadable;
    let link = read.link.as_ref().map(|link| json!(link));
    let same = last.is_some_and(|last| {
        let same_page = last.url.as_deref() == Some(read.url.as_str());
        same_page && last.reason.as_deref() == Some(read.shown.word()) && last.link == link
    });
    if !known && !same {
        let happened = Happened::new(KIND)
            .checked(Some(read.shown.word().to_owned()), read.url.clone())
            .read(Some(link), None);
        record(txn, row, happened, cx.ids().next(), cx.now()).await?;
    }
    if known || read.shown == Shown::Found {
        look_again(cx, txn, row.id).await?;
    }
    Ok(())
}

/// Begins the daily readings of these open entries again after the module was off, for those whose link was there at the
/// last reading. One that was due in the meantime comes at once.
pub(crate) async fn begin_again(
    cx: &ModuleContext,
    txn: &TenantTxn,
    rows: &[entry::Model],
) -> Result<(), DbErr> {
    let read: Vec<Uuid> = event::Entity::find()
        .select_only()
        .column(event::Column::SubmissionId)
        .distinct()
        .filter(event::Column::Kind.eq(KIND))
        .into_tuple()
        .all(txn.conn())
        .await?;
    for row in rows.iter().filter(|row| read.contains(&row.id)) {
        let newest = last(txn, row.id).await?;
        let Some(newest) = newest.filter(|event| was_found(Some(event))) else {
            continue;
        };
        cx.jobs().withdraw(txn, &CHECK, row.id).await?;
        let due = newest.created_at + EVERY;
        look_at(cx, txn, row.id, due.max(cx.now())).await?;
    }
    Ok(())
}

/// Queues the reading of tomorrow.
async fn look_again(cx: &ModuleContext, txn: &TenantTxn, entry: Uuid) -> Result<(), DbErr> {
    look_at(cx, txn, entry, cx.now() + EVERY).await
}

/// Queues a reading. Its key names the day, so two readings of one day queue it once.
async fn look_at(
    cx: &ModuleContext,
    txn: &TenantTxn,
    entry: Uuid,
    at: OffsetDateTime,
) -> Result<(), DbErr> {
    let key = format!("{entry}:{}", at.date());
    let job = NewJob::about(CHECK, entry).key(key).at(at);
    cx.jobs().add(txn, job).await?;
    Ok(())
}

/// The daily reading of one entry's page.
pub(crate) struct CheckLinkBack;

/// An entry whose link back is watched: the entry, its last reading, and the pages to read.
pub(crate) struct Watched {
    row: entry::Model,
    last: event::Model,
    website: String,
    destination: Playbook,
}

/// The entry when its link is still watched: it is open, the link was there, and the product still has its website.
pub(crate) async fn watched(
    cx: &ModuleContext,
    scope: &TenantScope,
    id: Uuid,
) -> Result<Option<Watched>, JobError> {
    let txn = cx.txn(scope).await?;
    let row = entry::Entity::find_by_id(id).one(txn.conn()).await?;
    let Some(row) = row.filter(|row| !CLOSED.contains(&row.state)) else {
        return Ok(None);
    };
    let last = last(&txn, id).await?;
    let Some(last) = last.filter(|last| was_found(Some(last))) else {
        return Ok(None);
    };
    let profile = profiles::find(&txn, ProjectId::from(row.project_id)).await?;
    txn.rollback().await?;
    let playbook = destinations(cx)
        .ok()
        .and_then(|catalogue| catalogue.get(&row.destination_id).cloned());
    let playbook = playbook.filter(|playbook| is_asked(playbook, row.plan.as_deref()));
    let website = profile.and_then(|profile| profile.website_url);
    Ok(website.zip(playbook).map(|(website, destination)| Watched {
        row,
        last,
        website,
        destination,
    }))
}

/// Keeps what the daily reading found, with the record an alert names when the link is not there any more. Nothing is
/// kept when a person had a page read in the meantime: theirs is the newer one, and it queued its own next reading.
pub(crate) async fn keep_daily(
    cx: &ModuleContext,
    scope: &TenantScope,
    workspace: &Workspace,
    watched: &Watched,
    read: &LinkBack,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let newest = last(&txn, watched.row.id).await?;
    if newest.map(|event| event.id) != Some(watched.last.id) {
        return Ok(());
    }
    keep(cx, &txn, &watched.row, Some(&watched.last), read).await?;
    if matches!(read.shown, Shown::Missing | Shown::Gone)
        && let Ok(research) = cx.service::<dyn Research>(scope).await
    {
        let run = RunId(cx.ids().next());
        let lost = lost(&watched.row, &watched.destination, read, run, cx.now());
        // A project that is gone by now needs no record.
        let _gone = research.record(&cx.call(workspace), &txn, lost).await?;
    }
    txn.commit().await?;
    Ok(())
}

#[async_trait]
impl JobHandler<ModuleContext> for CheckLinkBack {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(watched) = watched(cx, &scope, id).await? else {
            return Ok(());
        };
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let website = Some(watched.website.clone());
        let page = page_to_read(None, Some(&watched.last), website);
        let Ok((url, website)) = page else {
            return Ok(());
        };
        let read = read(
            &cx.outbound_for(&scope),
            url,
            &website,
            &watched.destination.url,
        )
        .await;
        keep_daily(cx, &scope, &workspace, &watched, &read).await
    }

    /// A reading that gave up still queues the next one. One the host cancelled because the module stayed off does not:
    /// [`begin_again`] queues it when the module is on again.
    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        if matches!(end, JobEnd::Cancelled) {
            return Ok(());
        }
        tracing::warn!("{NOT_READ}");
        let txn = cx.txn(&job.scope()?).await?;
        look_again(cx, &txn, job.record()?).await?;
        txn.commit().await?;
        Ok(())
    }
}

/// A link back that went away, kept as a completed run of Pinler itself: the record an alert names.
fn lost(
    row: &entry::Model,
    destination: &Playbook,
    read: &LinkBack,
    run: RunId,
    at: OffsetDateTime,
) -> RecordRun {
    let mut details = Map::new();
    details.insert("submissionId".to_owned(), json!(row.id));
    details.insert("destinationId".to_owned(), json!(row.destination_id));
    let mut input = details.clone();
    input.insert("url".to_owned(), json!(read.url));
    let observation = Observation {
        kind: "link-back".to_owned(),
        label: destination.name.clone(),
        value: Some(Observed::Text(read.shown.word().to_owned())),
        url: Some(read.url.clone()),
        details: Some(details),
    };
    RecordRun {
        id: run,
        project: ProjectId::from(row.project_id),
        capability: LINK_BACK_CHECK.to_owned(),
        series_key: format!("link-back:{}", row.id),
        input,
        observations: vec![observation],
        recommendations: Vec::new(),
        at,
        trigger: Some(LINK_BACK_MISSING.to_string()),
    }
}
