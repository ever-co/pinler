// SPDX-License-Identifier: Apache-2.0
//! The weekly look for new destinations. Every project with a profile has a chain of jobs: a look reads the sites the
//! answers of the research cite and the lists that prepared lists link to, keeps those the catalog does not hold with
//! when each was first and last seen, and queues the next look for the project's hour of the next week. The first look
//! takes stock; a later one that sees a destination for the first time records a run, which raises the alert of new
//! destinations.

use std::collections::HashMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Call;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_http::ApiError;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_research_api::{RecordRun, Research, RunId};
use ever_pinler_research_data_api::{Observation, Observed, ResearchData};
use sea_orm::ActiveValue::Set;
use sea_orm::{
    ColumnTrait as _, EntityTrait as _, QueryFilter as _, QueryOrder as _, QuerySelect as _,
};
use serde_json::{Map, json};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::catalogue::destinations;
use crate::profiles;
use crate::ranking::{Candidate, LinkedList, ListReading, candidates, linked_lists, owned_hosts};
use crate::tables::kinds::FoundKind;
use crate::tables::{entry, event, found, look, profile};

const DISCOVER: JobKind = JobKind::from_static("discover-destinations");
/// The capability of the runs that record new destinations.
pub(crate) const DISCOVERY: &str = "destination-discovery";
/// Seconds in a week.
const WEEK: i64 = 7 * 24 * 3_600;
/// What the log says when a look fails.
const NOT_LOOKED: &str = "Pinler could not look for new destinations. It looks again next week.";
/// A look reads the store of the research and nothing outside Pinler, so a turn needs little time.
const LONGEST: std::time::Duration = std::time::Duration::from_secs(120);

/// The kind of job.
pub(crate) fn declared() -> JobDecl<ModuleContext> {
    JobDecl::new(DISCOVER, Discover).limit(LONGEST)
}

/// A destination one look saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Seen {
    pub(crate) kind: FoundKind,
    /// The host of a site, or `owner/name` of a list, in lower case.
    pub(crate) key: String,
    pub(crate) url: String,
    pub(crate) mentions: u64,
}

/// What a look saw: the cited sites, then the linked lists.
pub(crate) fn seen(sites: Vec<Candidate>, lists: Vec<LinkedList>) -> Vec<Seen> {
    let sites = sites.into_iter().map(|site| Seen {
        kind: FoundKind::Site,
        url: format!("https://{}", site.site),
        key: site.site,
        mentions: site.citations,
    });
    let lists = lists.into_iter().map(|list| Seen {
        kind: FoundKind::List,
        key: list.repository.to_lowercase(),
        url: list.url,
        mentions: u64::try_from(list.linked_from.len()).unwrap_or_default(),
    });
    sites.chain(lists).collect()
}

/// What a look saw that no look saw before. The first look takes stock, so nothing it sees is new.
pub(crate) fn new_ones<'a>(
    seen: &'a [Seen],
    known: &[(FoundKind, String)],
    looked_before: bool,
) -> Vec<&'a Seen> {
    if !looked_before {
        return Vec::new();
    }
    let is_known = |one: &Seen| {
        known
            .iter()
            .any(|(kind, key)| *kind == one.kind && *key == one.key)
    };
    seen.iter().filter(|one| !is_known(one)).collect()
}

/// The second of the week a project's looks fall on: a whole hour, spread over the week by the project's id.
fn phase(project: Uuid) -> i64 {
    let hours = project.as_u128() % (7 * 24);
    i64::try_from(hours).unwrap_or_default() * 3_600
}

/// The next look after `now`, at the project's hour of the week.
pub(crate) fn next_look(project: Uuid, now: OffsetDateTime) -> OffsetDateTime {
    let at = now.unix_timestamp();
    let since = (at - phase(project)).rem_euclid(WEEK);
    let next = at - since + WEEK;
    OffsetDateTime::from_unix_timestamp(next).unwrap_or(now)
}

/// The first look of a project, queued when its profile is saved. A save while it waits queues nothing more; a save
/// after it ran looks once more, and both chains then wait for the same job of the next week.
pub(crate) fn first_look(project: Uuid) -> NewJob {
    NewJob::about(DISCOVER, project).key(format!("{project}:first"))
}

/// The look of the next week. Its key is its moment, so two chains of one project become one.
fn later_look(project: Uuid, at: OffsetDateTime) -> NewJob {
    let key = format!("{project}:{}", at.unix_timestamp());
    NewJob::about(DISCOVER, project).key(key).at(at)
}

/// Begins the weekly looks of every project with a profile again after the module was off. One that was due in the
/// meantime comes at once.
pub(crate) async fn begin_again(cx: &ModuleContext, txn: &TenantTxn) -> Result<(), DbErr> {
    let looks = look::Entity::find().all(txn.conn()).await?;
    let next: HashMap<Uuid, OffsetDateTime> = looks
        .into_iter()
        .map(|look| (look.project_id, look.next_at))
        .collect();
    let projects: Vec<Uuid> = profile::Entity::find()
        .select_only()
        .column(profile::Column::ProjectId)
        .into_tuple()
        .all(txn.conn())
        .await?;
    for project in projects {
        cx.jobs().withdraw(txn, &DISCOVER, project).await?;
        let job = match next.get(&project) {
            Some(at) => later_look(project, (*at).max(cx.now())),
            None => first_look(project),
        };
        cx.jobs().add(txn, job).await?;
    }
    Ok(())
}

/// The readings of the lists that prepared lists link to, newest first, each with the destination of its entry.
pub(crate) async fn list_readings(
    txn: &TenantTxn,
    project: ProjectId,
) -> Result<Vec<ListReading>, DbErr> {
    let readings: Vec<(Uuid, Option<Vec<String>>)> = event::Entity::find()
        .select_only()
        .column(event::Column::SubmissionId)
        .column(event::Column::LinkedLists)
        .filter(event::Column::ProjectId.eq(project.uuid()))
        .filter(event::Column::LinkedLists.is_not_null())
        .order_by_desc(event::Column::CreatedAt)
        .order_by_desc(event::Column::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let entries: Vec<(Uuid, String)> = entry::Entity::find()
        .select_only()
        .column(entry::Column::Id)
        .column(entry::Column::DestinationId)
        .filter(entry::Column::ProjectId.eq(project.uuid()))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let destination_of: HashMap<String, String> = entries
        .into_iter()
        .map(|(id, destination)| (id.to_string(), destination))
        .collect();
    let readings = readings.into_iter().filter_map(|(entry, lists)| {
        let entry = entry.to_string();
        let destination_id = destination_of.get(&entry)?.clone();
        Some(ListReading {
            entry,
            destination_id,
            lists: lists.unwrap_or_default(),
        })
    });
    Ok(readings.collect())
}

/// One look: what the research cites and what prepared lists link to, less what the catalog holds and the product's
/// own sites. None when the project or its profile is gone, which ends the chain.
async fn look(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
) -> Result<Option<Vec<Seen>>, ApiError> {
    let projects = cx.service::<dyn Projects>(scope).await?;
    let Ok(found) = projects.find(call, project).await? else {
        return Ok(None);
    };
    let txn = cx.txn(scope).await?;
    let profile = profiles::find(&txn, project).await?;
    let readings = list_readings(&txn, project).await?;
    txn.rollback().await?;
    let Some(profile) = profile else {
        return Ok(None);
    };
    let catalogue = destinations(cx)?;
    let owned = owned_hosts(&found.domain, profile.website_url.as_deref());
    let cited = match cx.service::<dyn ResearchData>(scope).await {
        Ok(research) => research.cited_sites(call, project).await??,
        Err(_) => Vec::new(),
    };
    let cited = cited.into_iter().map(|site| Candidate {
        site: site.site,
        citations: site.citations,
    });
    let sites = candidates(cited, catalogue.all(), &owned);
    let repository = profile.repository_url.as_deref();
    let lists = linked_lists(readings, catalogue.all(), repository);
    Ok(Some(seen(sites, lists)))
}

/// The run that records the destinations seen for the first time, the record the alert names.
fn discovered(project: ProjectId, new: &[&Seen], run: RunId, at: OffsetDateTime) -> RecordRun {
    let observations = new.iter().map(|one| {
        let mut details = Map::new();
        details.insert("kind".to_owned(), json!(kind_word(one.kind)));
        details.insert("mentions".to_owned(), json!(one.mentions));
        Observation {
            kind: "destination".to_owned(),
            label: one.key.clone(),
            value: Some(Observed::Text("new".to_owned())),
            url: Some(one.url.clone()),
            details: Some(details),
        }
    });
    let mut input = Map::new();
    input.insert("projectId".to_owned(), json!(project.uuid()));
    RecordRun {
        id: run,
        project,
        capability: DISCOVERY.to_owned(),
        series_key: format!("discovery:{}", project.uuid()),
        input,
        observations: observations.collect(),
        recommendations: Vec::new(),
        at,
        trigger: Some(crate::alert_kinds::DESTINATIONS_FOUND.to_string()),
    }
}

/// The word the API writes for a kind.
pub(crate) const fn kind_word(kind: FoundKind) -> &'static str {
    match kind {
        FoundKind::Site => "site",
        FoundKind::List => "list",
    }
}

/// What one look saw, kept in one transaction with the next look: new rows for what no look saw before, the newest
/// sighting for the rest, and the run that raises the alert when something is new.
async fn keep(
    cx: &ModuleContext,
    txn: &TenantTxn,
    call: &Call,
    project: ProjectId,
    seen: &[Seen],
) -> Result<(), ApiError> {
    let now = cx.now();
    let id = project.uuid();
    let rows = found::Entity::find()
        .filter(found::Column::ProjectId.eq(id))
        .all(txn.conn())
        .await?;
    let looked = look::Entity::find_by_id(id).one(txn.conn()).await?;
    let known: Vec<(FoundKind, String)> =
        rows.iter().map(|row| (row.kind, row.key.clone())).collect();
    let new = new_ones(seen, &known, looked.is_some());
    for one in seen {
        let mentions = i64::try_from(one.mentions).unwrap_or(i64::MAX);
        let row = rows
            .iter()
            .find(|row| row.kind == one.kind && row.key == one.key);
        if let Some(row) = row {
            let change = found::ActiveModel {
                id: Set(row.id),
                url: Set(one.url.clone()),
                mentions: Set(mentions),
                last_seen_at: Set(now),
                ..Default::default()
            };
            found::Entity::update(change).exec(txn.conn()).await?;
            continue;
        }
        let added = found::ActiveModel {
            id: Set(cx.ids().next()),
            workspace_id: Set(txn.scope().workspace().uuid()),
            project_id: Set(id),
            kind: Set(one.kind),
            key: Set(one.key.clone()),
            url: Set(one.url.clone()),
            mentions: Set(mentions),
            first_seen_at: Set(now),
            last_seen_at: Set(now),
        };
        found::Entity::insert(added).exec(txn.conn()).await?;
    }
    let next_at = next_look(id, now);
    let first_looked_at = looked.as_ref().map_or(now, |looked| looked.first_looked_at);
    let stamp = look::ActiveModel {
        project_id: Set(id),
        workspace_id: Set(txn.scope().workspace().uuid()),
        first_looked_at: Set(first_looked_at),
        looked_at: Set(now),
        next_at: Set(next_at),
    };
    if looked.is_some() {
        look::Entity::update(stamp).exec(txn.conn()).await?;
    } else {
        look::Entity::insert(stamp).exec(txn.conn()).await?;
    }
    if !new.is_empty()
        && let Ok(research) = cx.service::<dyn Research>(txn.scope()).await
    {
        let record = discovered(project, &new, RunId(cx.ids().next()), now);
        research.record(call, txn, record).await??;
    }
    cx.jobs().add(txn, later_look(id, next_at)).await?;
    Ok(())
}

/// The weekly look of one project.
pub(crate) struct Discover;

#[async_trait]
impl JobHandler<ModuleContext> for Discover {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        // A workspace that is gone takes its projects with it.
        let Some(workspace) = cx.workspaces().get(scope.workspace()).await? else {
            return Ok(());
        };
        let call = cx.call(&workspace);
        let project = ProjectId::from(id);
        let looked = match look(cx, &scope, &call, project).await {
            Ok(Some(seen)) => kept(cx, &scope, &call, project, &seen).await,
            Ok(None) => return Ok(()),
            Err(error) => Err(error),
        };
        if looked.is_err() {
            tracing::warn!("{NOT_LOOKED}");
            return queue_later(cx, &scope, id).await;
        }
        Ok(())
    }

    /// A look that gave up still queues the next one, so the chain of a project does not break. One the host
    /// cancelled because the module stayed off does not: [`begin_again`] queues it when the module is on again.
    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        if matches!(end, JobEnd::Cancelled) {
            return Ok(());
        }
        let (scope, id) = (job.scope()?, job.record()?);
        queue_later(cx, &scope, id).await
    }
}

/// Keeps what a look saw in a transaction of its own.
async fn kept(
    cx: &ModuleContext,
    scope: &TenantScope,
    call: &Call,
    project: ProjectId,
    seen: &[Seen],
) -> Result<(), ApiError> {
    let txn = cx.txn(scope).await?;
    keep(cx, &txn, call, project, seen).await?;
    txn.commit().await?;
    Ok(())
}

/// Queues the look of the next week after a look that failed.
async fn queue_later(cx: &ModuleContext, scope: &TenantScope, id: Uuid) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let at = next_look(id, cx.now());
    cx.jobs().add(&txn, later_look(id, at)).await?;
    txn.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use time::macros::datetime;
    use uuid::Uuid;

    use super::{Seen, WEEK, new_ones, next_look};
    use crate::tables::kinds::FoundKind;

    fn site(key: &str) -> Seen {
        Seen {
            kind: FoundKind::Site,
            key: key.to_owned(),
            url: format!("https://{key}"),
            mentions: 2,
        }
    }

    #[test]
    fn the_first_look_takes_stock_and_a_later_one_tells_what_it_had_not_seen() {
        let seen = [site("menus.example.com"), site("cafe-guide.example.com")];
        let known = [(FoundKind::Site, "menus.example.com".to_owned())];
        assert!(new_ones(&seen, &[], false).is_empty(), "the first look");
        let new = new_ones(&seen, &known, true);
        assert_eq!(new, [&seen[1]]);
        let listed = [(FoundKind::List, "cafe-guide.example.com".to_owned())];
        assert_eq!(
            new_ones(&seen, &listed, true).len(),
            2,
            "a list is not a site"
        );
    }

    #[test]
    fn a_project_looks_at_its_own_hour_once_a_week() {
        let project = Uuid::from_u128(30);
        let now = datetime!(2026-12-15 09:20 UTC);
        let next = next_look(project, now);
        assert!(next > now);
        assert!(next - now <= time::Duration::seconds(WEEK));
        assert_eq!(next.minute(), 0, "a whole hour");
        assert_eq!(
            next_look(project, next),
            next + time::Duration::seconds(WEEK)
        );
        let other = next_look(Uuid::from_u128(31), now);
        assert_eq!(
            other - next,
            time::Duration::hours(1),
            "the next project an hour later"
        );
    }
}
