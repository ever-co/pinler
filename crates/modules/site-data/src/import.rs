// SPDX-License-Identifier: Apache-2.0
//! The imports of a connection: the first one, newest day first, and one every day.
//!
//! An import reads a few days per attempt, replaces each day in a transaction of its own and then queues itself for
//! the rest, so a restart loses at most the day being read. No transaction stays open while a source answers. Every
//! connection carries its own chain of daily jobs: a module sees one workspace at a time, so nothing scans them all.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Call, CallError, Failure, Nothing};
use ever_pinler_core::name::JobKind;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler, NewJob};
use ever_pinler_module_api::{ModuleContext, Resume};
use ever_pinler_site_source_api::{
    Day, SearchDayAsk, SearchTotalsAsk, SiteSource, SourceDescription, VisitDayAsk, VisitRow,
};
use sea_orm::prelude::Uuid;
use time::OffsetDateTime;

use crate::domain::days::{Days, FRESH_DAYS, daily_import, first_import};
use crate::domain::pages::Site;
use crate::reach::{self, Unreachable};
use crate::store::{self, SearchDay, Written, connections};
use crate::tables::kinds::{ConnectionState, Data, DayState, ImportKind, ImportState};
use crate::tables::setup::connection;
use crate::tables::work::import;
use crate::{falls, index};

const IMPORT: JobKind = JobKind::from_static("import");
const DAILY: JobKind = JobKind::from_static("daily");

/// The days one attempt reads when the operator set nothing else.
const DAYS_PER_ATTEMPT: u32 = 7;
/// How many months back a first import reads when the operator set nothing else.
const FIRST_IMPORT_MONTHS: u32 = 16;
/// The most pages of one day the module follows.
const MOST_PAGES: usize = 500;
/// The daily import of a connection runs this long after the one before.
const A_DAY: Duration = Duration::from_hours(24);
/// A daily job that finds an import planned this recently belongs to a second chain of the same connection, left over
/// from before it was connected again, and ends it.
const ANOTHER_CHAIN: Duration = Duration::from_hours(20);

const REFUSED: &str = "The source refused the connected account. Connect it again.";
const DAY_FAILED: &str =
    "The source could not give this day. It is read again with the next import.";
const GAVE_UP: &str =
    "The source did not answer after several tries. The next daily import reads these days again.";

/// The two kinds of job.
pub(crate) fn declared() -> Vec<JobDecl<ModuleContext>> {
    vec![
        JobDecl::new(IMPORT, ImportDays).parallel(2),
        JobDecl::new(DAILY, DailyImport),
    ]
}

/// The job that reads on in an import, keyed by the day it reads next so a second one is not queued beside it.
pub(crate) fn import_job(work: &import::Model) -> NewJob {
    let next = work
        .next_day
        .map_or_else(String::new, |day| Day(day).to_string());
    NewJob::about(IMPORT, work.id).key(format!("{}:{next}", work.id))
}

/// The daily job of a connection, at this time.
pub(crate) fn daily_job(connection: Uuid, at: OffsetDateTime) -> NewJob {
    let mut job = NewJob::about(DAILY, connection).key(format!("{connection}:{}", at.date()));
    job.run_at = Some(at);
    job
}

/// What an attempt works with.
pub(crate) struct Reader {
    pub(crate) scope: TenantScope,
    pub(crate) call: Call,
    pub(crate) source: Arc<dyn SiteSource>,
    pub(crate) description: SourceDescription,
    pub(crate) connection: connection::Model,
}

impl Reader {
    /// The reader of a connection of this workspace that still reads, or nothing.
    pub(crate) async fn load(
        cx: &ModuleContext,
        scope: TenantScope,
        id: Uuid,
    ) -> Result<Option<Self>, JobError> {
        let txn = cx.txn(&scope).await?;
        let found = store::connection(&txn, id).await?;
        txn.rollback().await?;
        let Some(connection) = found else {
            return Ok(None);
        };
        Self::of(cx, scope, connection).await
    }

    /// What a failed call means for a job of this connection: a refused account marks it and ends the job, the rest is
    /// tried again later.
    pub(crate) async fn failed(
        &self,
        cx: &ModuleContext,
        failed: CallError,
    ) -> Result<(), JobError> {
        halted(cx, &self.scope, &self.connection, None, failed).await
    }

    /// The reader of a connection that still reads, or nothing.
    async fn of(
        cx: &ModuleContext,
        scope: TenantScope,
        connection: connection::Model,
    ) -> Result<Option<Self>, JobError> {
        let reads = matches!(
            connection.state,
            ConnectionState::FirstImport | ConnectionState::Ready
        );
        let workspace = cx.workspaces().get(scope.workspace()).await?;
        let (true, Some(workspace)) = (reads, workspace) else {
            return Ok(None);
        };
        let account = connection.account_id;
        let source = match reach::source(cx, &scope, &connection.plugin_id, account).await {
            Ok(source) => source,
            Err(Unreachable::Failed(why)) => return Err(JobError::retry(why)),
            Err(unreachable) => {
                refuse(cx, &scope, &connection, None, unreachable.sentence()).await?;
                return Ok(None);
            }
        };
        let call = cx.call(&workspace);
        let description = match source.describe(&call, Nothing {}).await {
            Ok(description) => description,
            Err(failed) => {
                halted(cx, &scope, &connection, None, failed).await?;
                return Ok(None);
            }
        };
        Ok(Some(Self {
            scope,
            call,
            source,
            description,
            connection,
        }))
    }

    fn site(&self) -> Site<'_> {
        let prefix = self.connection.scope_kind == "prefix";
        Site {
            host: &self.connection.site_host,
            prefix: prefix.then_some(self.connection.scope_value.as_str()),
        }
    }

    /// Every search row and total of a day, of every search type the source gives.
    async fn search_day(&self, day: Day) -> Result<SearchDay, CallError> {
        let mut found = SearchDay {
            written: Written {
                day,
                settled: true,
                cut: false,
            },
            rows: Vec::new(),
            totals: Vec::new(),
        };
        for search_type in self.description.search_types.iter().copied() {
            let mut page_token = None;
            for _ in 0..MOST_PAGES {
                let ask = SearchDayAsk {
                    property: self.connection.property.clone(),
                    day,
                    search_type,
                    page_token,
                };
                let page = self.source.search_day(&self.call, ask).await?;
                found.written.settled &= page.settled;
                found.written.cut |= page.cut;
                let kept = page
                    .rows
                    .into_iter()
                    .filter(|row| self.site().keeps_address(&row.page));
                found.rows.extend(kept.map(|row| (search_type, row)));
                page_token = page.next;
                if page_token.is_none() {
                    break;
                }
            }
            let ask = SearchTotalsAsk {
                property: self.connection.property.clone(),
                first: day,
                last: day,
                search_type,
                site: Some(self.connection.site_host.clone()),
            };
            let totals = self.source.search_totals(&self.call, ask).await?;
            found
                .totals
                .extend(totals.into_iter().map(|total| (search_type, total)));
        }
        Ok(found)
    }

    /// Every visit row of a day.
    async fn visit_day(&self, day: Day) -> Result<(Written, Vec<VisitRow>), CallError> {
        let mut written = Written {
            day,
            settled: true,
            cut: false,
        };
        let mut rows = Vec::new();
        let mut page_token = None;
        for _ in 0..MOST_PAGES {
            let ask = VisitDayAsk {
                property: self.connection.property.clone(),
                day,
                page_token,
                site: Some(self.connection.site_host.clone()),
            };
            let page = self.source.visit_day(&self.call, ask).await?;
            written.settled &= page.settled;
            written.cut |= page.cut;
            let kept = page
                .rows
                .into_iter()
                .filter(|row| self.site().keeps_landing_page(&row.page));
            rows.extend(kept);
            page_token = page.next;
            if page_token.is_none() {
                break;
            }
        }
        Ok((written, rows))
    }
}

/// Marks the connection refused and stops its open import, with the sentence a person reads.
async fn refuse(
    cx: &ModuleContext,
    scope: &TenantScope,
    connection: &connection::Model,
    work: Option<&import::Model>,
    sentence: &str,
) -> Result<(), JobError> {
    let txn = cx.txn(scope).await?;
    let fresh = store::connection(&txn, connection.id).await?;
    if let Some(fresh) = fresh {
        store::connection_is(
            &txn,
            &fresh,
            ConnectionState::Refused,
            Some(sentence),
            cx.now(),
        )
        .await?;
    }
    if let Some(work) = work {
        store::import_failed(&txn, work, sentence, cx.now()).await?;
    }
    txn.commit().await?;
    Ok(())
}

/// What a failed call means for the job: a refused account stops the connection and ends the job, the rest is tried
/// again later.
async fn halted(
    cx: &ModuleContext,
    scope: &TenantScope,
    connection: &connection::Model,
    work: Option<&import::Model>,
    failed: CallError,
) -> Result<(), JobError> {
    if failed.kind != Failure::Halt {
        return Err(JobError::from(failed));
    }
    let sentence = failed.person.as_deref().unwrap_or(REFUSED);
    refuse(cx, scope, connection, work, sentence).await
}

fn days_per_attempt(cx: &ModuleContext) -> u32 {
    let set = cx.env().parse::<u32>("PINLER_SITE_DATA_DAYS_PER_ATTEMPT");
    set.ok().flatten().unwrap_or(DAYS_PER_ATTEMPT).max(1)
}

/// How many months back a first import reads, as the operator set it.
pub(crate) fn first_import_months(cx: &ModuleContext) -> u32 {
    let set = cx
        .env()
        .parse::<u32>("PINLER_SITE_DATA_FIRST_IMPORT_MONTHS");
    set.ok().flatten().unwrap_or(FIRST_IMPORT_MONTHS).max(1)
}

/// The kinds of data a connection reads day by day.
fn read_data(connection: &connection::Model) -> Vec<Data> {
    let given = [
        (Data::Search, connection.gives_search),
        (Data::Visits, connection.gives_visits),
    ];
    let given = given.into_iter().filter(|(_, gives)| *gives);
    given.map(|(data, _)| data).collect()
}

/// Plans the first import of a new connection for each kind of data it reads, queues them, and starts its chain of
/// daily jobs a day later.
pub(crate) async fn start(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: &connection::Model,
    keeps_days: u32,
) -> Result<Vec<import::Model>, DbErr> {
    let today = Day(cx.now().date());
    let days = first_import(today, keeps_days, first_import_months(cx));
    let (ids, now) = (cx.ids(), cx.now());
    let mut planned = Vec::new();
    for data in read_data(connection) {
        let work = store::add_import(txn, ids, connection, ImportKind::First, data, days, now);
        let work = work.await?;
        cx.jobs().add(txn, import_job(&work)).await?;
        planned.push(work);
    }
    cx.jobs()
        .add(txn, daily_job(connection.id, now + A_DAY))
        .await?;
    Ok(planned)
}

/// Begins the daily imports of every connection again after the module was off, a day after the newest one, and the
/// checks of the pages that still wait for one. What was due in the meantime comes at once.
pub(crate) struct BeginAgain;

#[async_trait]
impl Resume for BeginAgain {
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError> {
        crate::social::jobs::resume(cx, txn).await?;
        let now = cx.now();
        for connection in connections::read_daily(txn).await? {
            stop(cx, txn, &connection).await?;
            let planned = connections::last_planned(txn, connection.id).await?;
            let at = planned.map_or(now, |planned| now.max(planned + A_DAY));
            cx.jobs().add(txn, daily_job(connection.id, at)).await?;
            index::begin_again(cx, txn, connection.id).await?;
        }
        Ok(())
    }
}

/// Takes back the daily job of a connection that reads no more.
pub(crate) async fn stop(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: &connection::Model,
) -> Result<(), DbErr> {
    cx.jobs()
        .withdraw(txn, &DAILY, connection.id)
        .await
        .map(drop)
}

/// Plans an import of days a person asked to be read again, for each kind of data asked, and queues them.
pub(crate) async fn repair(
    cx: &ModuleContext,
    txn: &TenantTxn,
    connection: &connection::Model,
    data: &[Data],
    days: Days,
) -> Result<Vec<import::Model>, DbErr> {
    let (ids, now) = (cx.ids(), cx.now());
    let mut planned = Vec::new();
    let asked = read_data(connection).into_iter();
    for one in asked.filter(|one| data.contains(one)) {
        let work = store::add_import(txn, ids, connection, ImportKind::Repair, one, days, now);
        let work = work.await?;
        cx.jobs().add(txn, import_job(&work)).await?;
        planned.push(work);
    }
    Ok(planned)
}

/// The days of an import.
const fn range_of(work: &import::Model) -> Days {
    Days {
        first: Day(work.from_day),
        last: Day(work.to_day),
    }
}

/// The rows of one day as a source gave them.
enum DayRows {
    Search(SearchDay),
    Visits((Written, Vec<VisitRow>)),
}

/// Reads on in one import.
pub(crate) struct ImportDays;

impl ImportDays {
    /// The import and its connection, when the import still has days to read.
    async fn load(
        cx: &ModuleContext,
        scope: &TenantScope,
        id: Uuid,
    ) -> Result<Option<(import::Model, connection::Model)>, JobError> {
        let txn = cx.txn(scope).await?;
        let work = store::import(&txn, id).await?;
        let open =
            work.filter(|work| matches!(work.state, ImportState::Waiting | ImportState::Running));
        let connection = match &open {
            Some(work) => store::connection(&txn, work.connection_id).await?,
            None => None,
        };
        txn.rollback().await?;
        Ok(open.zip(connection))
    }

    /// Whether a first import passes over this day: it was read before and the source will not change it, as when a
    /// project connects the same property again.
    async fn was_read(
        cx: &ModuleContext,
        reader: &Reader,
        work: &import::Model,
        day: Day,
    ) -> Result<bool, JobError> {
        if work.kind != ImportKind::First {
            return Ok(false);
        }
        let txn = cx.txn(&reader.scope).await?;
        let settled = connections::is_settled(&txn, work.connection_id, work.data, day).await?;
        txn.rollback().await?;
        Ok(settled)
    }

    /// Moves a first import over a day that was read before, without asking the source.
    async fn passed_over(
        cx: &ModuleContext,
        reader: &Reader,
        work: &import::Model,
        day: Day,
    ) -> Result<import::Model, JobError> {
        let txn = cx.txn(&reader.scope).await?;
        let after = range_of(work).after(day);
        let moved = store::import_moved_on(&txn, work, after, cx.now()).await?;
        txn.commit().await?;
        Ok(moved)
    }

    /// Reads one day and writes it in a transaction of its own. The import as it is after the day, or nothing when the
    /// source refused the account.
    async fn one_day(
        cx: &ModuleContext,
        reader: &Reader,
        work: import::Model,
        day: Day,
    ) -> Result<Option<import::Model>, JobError> {
        let range = range_of(&work);
        let read = match work.data {
            Data::Search => reader.search_day(day).await.map(DayRows::Search),
            Data::Visits => reader.visit_day(day).await.map(DayRows::Visits),
        };
        let txn = cx.txn(&reader.scope).await?;
        let (ids, now, connection) = (cx.ids(), cx.now(), &reader.connection);
        match read {
            Ok(DayRows::Search(rows)) => {
                store::replace_search_day(&txn, ids, connection, rows, now).await?;
            }
            Ok(DayRows::Visits((written, rows))) => {
                store::replace_visit_day(&txn, ids, connection, written, rows, now).await?;
            }
            Err(failed) if failed.kind == Failure::Permanent => {
                let written = Written {
                    day,
                    settled: false,
                    cut: false,
                };
                let sentence = failed.person.unwrap_or_else(|| DAY_FAILED.to_owned());
                let read = store::Read {
                    state: DayState::Failed,
                    row_count: 0,
                    reason: Some(sentence),
                };
                store::write_day_state(&txn, ids, connection, work.data, &written, read, now)
                    .await?;
            }
            Err(failed) => {
                txn.rollback().await?;
                let scope = &reader.scope;
                halted(cx, scope, connection, Some(&work), failed).await?;
                return Ok(None);
            }
        }
        let moved = store::import_moved_on(&txn, &work, range.after(day), now).await?;
        txn.commit().await?;
        Ok(Some(moved))
    }

    /// After the last day of an import: a first import makes its connection ready, and a daily one of search data tells
    /// when the clicks fell.
    async fn finished(
        cx: &ModuleContext,
        reader: &Reader,
        work: &import::Model,
    ) -> Result<(), JobError> {
        let txn = cx.txn(&reader.scope).await?;
        let connection = store::connection(&txn, work.connection_id).await?;
        let first = connection.filter(|connection| {
            work.kind == ImportKind::First && connection.state == ConnectionState::FirstImport
        });
        if let Some(connection) = first {
            store::connection_is(&txn, &connection, ConnectionState::Ready, None, cx.now()).await?;
        }
        if work.kind == ImportKind::Daily && work.data == Data::Search {
            falls::tell_if_fell(cx, &txn, &reader.scope, &reader.connection).await?;
        }
        txn.commit().await?;
        Ok(())
    }
}

#[async_trait]
impl JobHandler<ModuleContext> for ImportDays {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some((mut work, connection)) = Self::load(cx, &scope, id).await? else {
            return Ok(());
        };
        let Some(reader) = Reader::of(cx, scope, connection).await? else {
            return Ok(());
        };
        let mut read = 0;
        while read < days_per_attempt(cx) {
            let Some(day) = work.next_day.map(Day) else {
                break;
            };
            if Self::was_read(cx, &reader, &work, day).await? {
                work = Self::passed_over(cx, &reader, &work, day).await?;
                continue;
            }
            let Some(moved) = Self::one_day(cx, &reader, work, day).await? else {
                return Ok(());
            };
            work = moved;
            read += 1;
        }
        if work.next_day.is_none() {
            return Self::finished(cx, &reader, &work).await;
        }
        let txn = cx.txn(&reader.scope).await?;
        cx.jobs().add(&txn, import_job(&work)).await?;
        txn.commit().await?;
        Ok(())
    }

    async fn ended(&self, cx: &ModuleContext, job: &Job, _: &JobEnd) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let work = store::import(&txn, id).await?;
        let open =
            work.filter(|work| matches!(work.state, ImportState::Waiting | ImportState::Running));
        if let Some(work) = open {
            store::import_failed(&txn, &work, GAVE_UP, cx.now()).await?;
        }
        txn.commit().await?;
        Ok(())
    }
}

/// Plans the daily import of one connection, and queues the next one for a day later.
struct DailyImport;

impl DailyImport {
    /// Plans the import of one kind of data, unless one of its imports is still open.
    async fn plan(
        cx: &ModuleContext,
        txn: &TenantTxn,
        reader: &Reader,
        data: Data,
        today: Day,
    ) -> Result<(), JobError> {
        let connection = &reader.connection;
        if store::has_open_import(txn, connection.id, data).await? {
            return Ok(());
        }
        let since = today.minus(FRESH_DAYS);
        let open = store::oldest_open_day(txn, connection.id, data, since).await?;
        let days = daily_import(today, reader.description.corrects_days, open);
        let (ids, now) = (cx.ids(), cx.now());
        let work =
            store::add_import(txn, ids, connection, ImportKind::Daily, data, days, now).await?;
        cx.jobs().add(txn, import_job(&work)).await?;
        Ok(())
    }

    /// The connection of the job, unless another chain of daily jobs already reads it.
    async fn load(
        cx: &ModuleContext,
        scope: &TenantScope,
        id: Uuid,
    ) -> Result<Option<connection::Model>, JobError> {
        let txn = cx.txn(scope).await?;
        let Some(connection) = store::connection(&txn, id).await? else {
            txn.rollback().await?;
            return Ok(None);
        };
        let since = cx.now() - ANOTHER_CHAIN;
        let planned = connections::last_planned(&txn, connection.id).await?;
        txn.rollback().await?;
        let other = planned.is_some_and(|at| at >= since);
        Ok((!other).then_some(connection))
    }
}

#[async_trait]
impl JobHandler<ModuleContext> for DailyImport {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let (scope, id) = (job.scope()?, job.record()?);
        let Some(connection) = Self::load(cx, &scope, id).await? else {
            return Ok(());
        };
        let Some(reader) = Reader::of(cx, scope, connection).await? else {
            return Ok(());
        };
        let today = Day(cx.now().date());
        let given = [
            (Data::Search, reader.connection.gives_search),
            (Data::Visits, reader.connection.gives_visits),
        ];
        let txn = cx.txn(&reader.scope).await?;
        for (data, gives) in given {
            if gives {
                Self::plan(cx, &txn, &reader, data, today).await?;
            }
        }
        let per_day = reader.description.inspections_per_day;
        if let (true, Some(per_day)) = (reader.connection.gives_index, per_day) {
            index::plan_own(cx, &txn, &reader.connection, per_day).await?;
        }
        cx.jobs()
            .add(&txn, daily_job(reader.connection.id, cx.now() + A_DAY))
            .await?;
        txn.commit().await?;
        Ok(())
    }

    /// A daily job that gave up still queues the next one, so the chain of a connection does not break. One the host
    /// cancelled because the module stayed off does not: [`BeginAgain`] queues it when the module is on again.
    async fn ended(&self, cx: &ModuleContext, job: &Job, end: &JobEnd) -> Result<(), JobError> {
        if matches!(end, JobEnd::Cancelled) {
            return Ok(());
        }
        let (scope, id) = (job.scope()?, job.record()?);
        let txn = cx.txn(&scope).await?;
        let reads = store::connection(&txn, id)
            .await?
            .is_some_and(|connection| {
                matches!(
                    connection.state,
                    ConnectionState::FirstImport | ConnectionState::Ready
                )
            });
        if reads {
            cx.jobs().add(&txn, daily_job(id, cx.now() + A_DAY)).await?;
        }
        txn.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
