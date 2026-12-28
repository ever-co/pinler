// SPDX-License-Identifier: Apache-2.0
//! The table of jobs: what is to be done, and who is at it.
//!
//! A row says what happens next with its state and the time it is available at. Nobody touches it before that time. Who
//! works on it keeps moving the time ahead, so the hold of a server that died runs out on its own.
//!
//! Every claim raises the number `turn` and is made only while the number is what the claimer saw. So two servers never
//! hold the same row, with or without row locks; skipping the rows another one has locked only saves them the race. Every
//! result is written only while the number is still the same.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::{IdGenerator, JobId, WorkspaceId};
use ever_pinler_core::name::{JobKind, ModuleId, TableName};
use ever_pinler_db::{Db, DbErr, MigrationSet, NoPolicy, TableDecl, Txn, reference_to_workspace};
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, LockBehavior, LockType, OnConflict, Table};
use sea_orm::{
    ActiveValue, Condition, ConditionalStatement, ExprTrait, QueryOrder, QuerySelect, QueryTrait,
    TryInsertResult,
};
use sea_orm_migration::schema::{
    integer, pk_uuid, text, text_null, timestamp_with_time_zone, timestamp_with_time_zone_null,
    uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager};
use time::OffsetDateTime;

use crate::clock_table;
use crate::{Job, JobEnd, JobQueue, NewJob, RetrySchedule, WaitingFor};

/// How long the reason of a failure may be. The rest of it is cut off.
const LOG_LENGTH: usize = 1000;

/// What the log says when the last attempt took its server along.
const SERVER_STOPPED: &str = "the server stopped while it worked on the last attempt";

/// What happens next with a job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum State {
    /// It waits for its turn.
    #[sea_orm(string_value = "queued")]
    Queued,
    /// A server works on it.
    #[sea_orm(string_value = "running")]
    Running,
    /// It ended without being done, and its module has not been told yet.
    #[sea_orm(string_value = "ending")]
    Ending,
    /// Nothing. The row stays for whoever looks for the reason.
    #[sea_orm(string_value = "ended")]
    Ended,
}

/// How a job ended that was not done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, DeriveActiveEnum)]
#[sea_orm(rs_type = "String", db_type = "Text")]
pub(crate) enum Ending {
    #[sea_orm(string_value = "failed")]
    Failed,
    #[sea_orm(string_value = "past-limit")]
    PastLimit,
    #[sea_orm(string_value = "cancelled")]
    Cancelled,
    #[sea_orm(string_value = "skipped")]
    Skipped,
}

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_jobs")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) module: String,
    pub(crate) kind: String,
    pub(crate) workspace_id: Option<Uuid>,
    pub(crate) record: Option<Uuid>,
    /// Module, kind, workspace and the key of the module. Empty when a second one does no harm, and once it ended.
    #[sea_orm(unique)]
    pub(crate) only_one: Option<String>,
    pub(crate) state: State,
    pub(crate) available_at: OffsetDateTime,
    pub(crate) turn: i32,
    pub(crate) attempt: i32,
    /// How often its module was told about the end.
    pub(crate) told: i32,
    pub(crate) queued_at: OffsetDateTime,
    pub(crate) waits_for: Option<String>,
    /// Since when its module is off for the workspace.
    pub(crate) paused_since: Option<OffsetDateTime>,
    pub(crate) ending: Option<Ending>,
    pub(crate) log: Option<String>,
    pub(crate) ended_at: Option<OffsetDateTime>,
}

impl ActiveModelBehavior for ActiveModel {}

/// What a claim has to know about a kind.
#[derive(Debug, Clone)]
pub(crate) struct KindRule {
    pub(crate) retry: RetrySchedule,
    pub(crate) spends_money: bool,
    /// How many run at once for one workspace.
    pub(crate) in_a_workspace: Option<u32>,
}

/// The kinds a claim looks for.
pub(crate) type Wanted = BTreeMap<(ModuleId, JobKind), KindRule>;

/// What a claimed row is claimed for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Step {
    /// An attempt.
    Run,
    /// To tell its module how it ended.
    Tell(JobEnd),
}

/// The right to work on a row, until somebody else claims it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Hold {
    id: Uuid,
    turn: i32,
}

/// A row this server works on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Claimed {
    pub(crate) hold: Hold,
    pub(crate) module: ModuleId,
    pub(crate) job: Job,
    pub(crate) step: Step,
    /// How often its module was told, this time included.
    pub(crate) told: u32,
    pub(crate) paused_since: Option<OffsetDateTime>,
}

/// Why a job goes back into the queue.
#[derive(Debug, Clone, Default)]
pub(crate) struct PutBack {
    pub(crate) wait: Duration,
    /// Whether the attempt does not count.
    pub(crate) gives_back: bool,
    pub(crate) log: Option<String>,
    pub(crate) waits_for: Option<WaitingFor>,
    pub(crate) paused_since: Option<OffsetDateTime>,
}

/// The table of jobs. A copy shares the same connections.
#[derive(Clone)]
pub struct JobTable {
    pub(crate) db: Db,
    pub(crate) clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
}

impl JobTable {
    /// Over these connections.
    #[must_use]
    pub fn new(db: Db, clock: Arc<dyn Clock>, ids: Arc<dyn IdGenerator>) -> Self {
        Self { db, clock, ids }
    }

    /// Takes the job of one of these kinds that waits longest, apart from these jobs. None: there is nothing to do.
    pub(crate) async fn claim(
        &self,
        wanted: &Wanted,
        apart_from: &BTreeSet<JobId>,
        hold: Duration,
    ) -> Result<Option<Claimed>, DbErr> {
        if wanted.is_empty() {
            return Ok(None);
        }
        loop {
            let txn = self.db.plain_txn().await?;
            let mine = apart_from.iter().map(|id| id.uuid());
            let free = due(wanted, self.clock.now())
                .filter(Column::Id.is_not_in(mine))
                .lock_with_behavior(LockType::Update, LockBehavior::SkipLocked);
            let Some(row) = free.one(txn.conn()).await? else {
                txn.commit().await?;
                return Ok(None);
            };
            let claimed = self.take(row, wanted, hold, &txn).await?;
            txn.commit().await?;
            if claimed.is_some() {
                return Ok(claimed);
            }
        }
    }

    /// Claims the row as it was seen. None: another one was faster.
    pub(crate) async fn take(
        &self,
        row: Model,
        wanted: &Wanted,
        hold: Duration,
        txn: &Txn,
    ) -> Result<Option<Claimed>, DbErr> {
        let now = self.clock.now();
        let claimed = claimed(&row, wanted)?;
        let mut change = ActiveModel {
            turn: ActiveValue::Set(claimed.hold.turn),
            available_at: ActiveValue::Set(now + hold),
            ..Default::default()
        };
        match &claimed.step {
            Step::Run => {
                change.state = ActiveValue::Set(State::Running);
                change.attempt = ActiveValue::Set(signed(claimed.job.attempt));
                change.waits_for = ActiveValue::Set(None);
            }
            Step::Tell(end) => {
                change.told = ActiveValue::Set(signed(claimed.told));
                set_end(&mut change, end);
            }
        }
        let written = Entity::update_many()
            .set(change)
            .filter(Column::Id.eq(row.id))
            .filter(Column::Turn.eq(row.turn))
            .filter(Column::AvailableAt.lte(now))
            .exec(txn.conn())
            .await?;
        Ok((written.rows_affected == 1).then_some(claimed))
    }

    /// Keeps the hold for so long from now on. False: somebody else has it.
    pub(crate) async fn renew(&self, hold: Hold, length: Duration) -> Result<bool, DbErr> {
        let change = ActiveModel {
            available_at: ActiveValue::Set(self.clock.now() + length),
            ..Default::default()
        };
        self.write(hold, change).await
    }

    /// The job is done, and nothing about it is left to say.
    pub(crate) async fn done(&self, hold: Hold) -> Result<bool, DbErr> {
        let txn = self.db.plain_txn().await?;
        let gone = Entity::delete_many()
            .filter(Column::Id.eq(hold.id))
            .filter(Column::Turn.eq(hold.turn))
            .exec(txn.conn())
            .await?;
        txn.commit().await?;
        Ok(gone.rows_affected == 1)
    }

    /// Puts a job back into the queue.
    pub(crate) async fn put_back(&self, claimed: &Claimed, back: &PutBack) -> Result<bool, DbErr> {
        let used = claimed
            .job
            .attempt
            .saturating_sub(u32::from(back.gives_back));
        let change = ActiveModel {
            state: ActiveValue::Set(State::Queued),
            available_at: ActiveValue::Set(self.clock.now() + back.wait),
            attempt: ActiveValue::Set(signed(used)),
            waits_for: ActiveValue::Set(back.waits_for.map(|one| word_of(one).to_owned())),
            paused_since: ActiveValue::Set(back.paused_since),
            log: ActiveValue::Set(back.log.as_deref().map(readable)),
            ..Default::default()
        };
        self.write(claimed.hold, change).await
    }

    /// The job ended without being done. Its module is still to be told, and this server goes on to do it.
    pub(crate) async fn end(&self, hold: Hold, end: &JobEnd) -> Result<bool, DbErr> {
        let mut change = ActiveModel {
            told: ActiveValue::Set(1),
            ..Default::default()
        };
        set_end(&mut change, end);
        self.write(hold, change).await
    }

    /// Its module could not be told. It is told again after the wait.
    pub(crate) async fn tell_later(&self, hold: Hold, wait: Duration) -> Result<bool, DbErr> {
        let change = ActiveModel {
            available_at: ActiveValue::Set(self.clock.now() + wait),
            ..Default::default()
        };
        self.write(hold, change).await
    }

    /// Nothing more happens with the job.
    pub(crate) async fn close(&self, hold: Hold) -> Result<bool, DbErr> {
        let change = ActiveModel {
            state: ActiveValue::Set(State::Ended),
            ended_at: ActiveValue::Set(Some(self.clock.now())),
            only_one: ActiveValue::Set(None),
            ..Default::default()
        };
        self.write(hold, change).await
    }

    /// Its module is on again.
    pub(crate) async fn resume(&self, hold: Hold) -> Result<bool, DbErr> {
        let change = ActiveModel {
            paused_since: ActiveValue::Set(None),
            ..Default::default()
        };
        self.write(hold, change).await
    }

    /// The job is not done because its module is off, and nobody needs to hear of it.
    pub(crate) async fn skip(&self, hold: Hold) -> Result<bool, DbErr> {
        let change = ActiveModel {
            state: ActiveValue::Set(State::Ended),
            ending: ActiveValue::Set(Some(Ending::Skipped)),
            ended_at: ActiveValue::Set(Some(self.clock.now())),
            only_one: ActiveValue::Set(None),
            ..Default::default()
        };
        self.write(hold, change).await
    }

    async fn write(&self, hold: Hold, change: ActiveModel) -> Result<bool, DbErr> {
        let txn = self.db.plain_txn().await?;
        let written = Entity::update_many()
            .set(change)
            .filter(Column::Id.eq(hold.id))
            .filter(Column::Turn.eq(hold.turn))
            .exec(txn.conn())
            .await?;
        txn.commit().await?;
        Ok(written.rows_affected == 1)
    }

    /// Removes the rows of jobs that ended longer ago than this.
    pub(crate) async fn forget(&self, after: Duration) -> Result<u64, DbErr> {
        let txn = self.db.plain_txn().await?;
        let gone = Entity::delete_many()
            .filter(Column::State.eq(State::Ended))
            .filter(Column::EndedAt.lt(self.clock.now() - after))
            .exec(txn.conn())
            .await?;
        txn.commit().await?;
        Ok(gone.rows_affected)
    }
}

impl std::fmt::Debug for JobTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("JobTable")
    }
}

#[async_trait]
impl JobQueue for JobTable {
    async fn add(&self, txn: &Txn, module: &ModuleId, job: NewJob) -> Result<Option<JobId>, DbErr> {
        let id = JobId::new(self.ids.as_ref());
        let now = self.clock.now();
        let workspace = txn.workspace();
        let only_one = job
            .key
            .map(|key| only_one(module, &job.kind, workspace, &key));
        let row = ActiveModel {
            id: ActiveValue::Set(id.uuid()),
            module: ActiveValue::Set(module.to_string()),
            kind: ActiveValue::Set(job.kind.to_string()),
            workspace_id: ActiveValue::Set(workspace.map(WorkspaceId::uuid)),
            record: ActiveValue::Set(job.record),
            only_one: ActiveValue::Set(only_one),
            state: ActiveValue::Set(State::Queued),
            available_at: ActiveValue::Set(job.run_at.unwrap_or(now)),
            turn: ActiveValue::Set(0),
            attempt: ActiveValue::Set(0),
            told: ActiveValue::Set(0),
            queued_at: ActiveValue::Set(now),
            waits_for: ActiveValue::Set(None),
            paused_since: ActiveValue::Set(None),
            ending: ActiveValue::Set(None),
            log: ActiveValue::Set(None),
            ended_at: ActiveValue::Set(None),
        };
        let there_already = OnConflict::column(Column::OnlyOne).do_nothing().to_owned();
        let added = Entity::insert(row)
            .on_conflict(there_already)
            .try_insert()
            .exec_without_returning(txn.conn())
            .await?;
        Ok(matches!(added, TryInsertResult::Inserted(1)).then_some(id))
    }

    async fn withdraw(
        &self,
        txn: &Txn,
        module: &ModuleId,
        kind: &JobKind,
        record: Uuid,
    ) -> Result<u64, DbErr> {
        let workspace = txn.workspace().map(WorkspaceId::uuid);
        let of_workspace = match workspace {
            Some(workspace) => Column::WorkspaceId.eq(workspace),
            None => Column::WorkspaceId.is_null(),
        };
        let gone = Entity::delete_many()
            .filter(Column::Module.eq(module.as_str()))
            .filter(Column::Kind.eq(kind.as_str()))
            .filter(Column::Record.eq(record))
            .filter(Column::State.eq(State::Queued))
            .filter(of_workspace)
            .exec(txn.conn())
            .await?;
        Ok(gone.rows_affected)
    }
}

fn only_one(
    module: &ModuleId,
    kind: &JobKind,
    workspace: Option<WorkspaceId>,
    key: &str,
) -> String {
    let workspace = workspace.map_or_else(|| "-".to_owned(), |id| id.to_string());
    format!("{module}/{kind}/{workspace}/{key}")
}

/// The same key for a job that moves into another workspace.
pub(crate) fn of_another_workspace(only_one: &str, from: WorkspaceId, to: WorkspaceId) -> String {
    only_one.replacen(&format!("/{from}/"), &format!("/{to}/"), 1)
}

/// The row of one of these kinds that waits longest.
fn due(wanted: &Wanted, now: OffsetDateTime) -> Select<Entity> {
    Entity::find()
        .filter(of_kinds(wanted, now))
        .filter(Column::State.ne(State::Ended))
        .filter(Column::AvailableAt.lte(now))
        .order_by_asc(Column::AvailableAt)
        .order_by_asc(Column::Id)
        .limit(1)
}

fn of_kinds(wanted: &Wanted, now: OffsetDateTime) -> Condition {
    let mut by_module: BTreeMap<&ModuleId, Vec<&str>> = BTreeMap::new();
    let mut any = Condition::any();
    for ((module, kind), rule) in wanted {
        match rule.in_a_workspace {
            None => by_module.entry(module).or_default().push(kind.as_str()),
            Some(most) => {
                let of_it = of_kind(module, kind).add(has_room(module, kind, most, now));
                any = any.add(of_it);
            }
        }
    }
    for (module, kinds) in by_module {
        let of_module = Column::Module
            .eq(module.as_str())
            .and(Column::Kind.is_in(kinds));
        any = any.add(of_module);
    }
    any
}

fn of_kind(module: &ModuleId, kind: &JobKind) -> Condition {
    Condition::all()
        .add(Column::Module.eq(module.as_str()))
        .add(Column::Kind.eq(kind.as_str()))
}

/// The workspace of the row has fewer of this kind in hand than it may.
fn has_room(module: &ModuleId, kind: &JobKind, most: u32, now: OffsetDateTime) -> Condition {
    let full = Entity::find()
        .select_only()
        .column(Column::WorkspaceId)
        .filter(of_kind(module, kind))
        .filter(Column::State.eq(State::Running))
        .filter(Column::AvailableAt.gt(now))
        .filter(Column::WorkspaceId.is_not_null())
        .group_by(Column::WorkspaceId)
        .having(Column::Id.count().gte(most))
        .into_query();
    Condition::any()
        .add(Column::WorkspaceId.is_null())
        .add(Column::WorkspaceId.not_in_subquery(full))
}

/// What claiming this row means, by the state it is in.
fn claimed(row: &Model, wanted: &Wanted) -> Result<Claimed, DbErr> {
    let wrong = |error: ever_pinler_core::name::NameError| DbErr::Type(error.to_string());
    let module = ModuleId::parse(row.module.as_str()).map_err(wrong)?;
    let kind = JobKind::parse(row.kind.as_str()).map_err(wrong)?;
    let rule = wanted.get(&(module.clone(), kind.clone()));
    let rule = rule.ok_or_else(|| DbErr::Custom(format!("nobody asked for {module} {kind}")))?;
    let used = unsigned(row.attempt);
    let step = match row.state {
        State::Running if rule.spends_money => Step::Tell(JobEnd::PastLimit),
        State::Running if rule.retry.wait_after(used).is_none() => Step::Tell(JobEnd::Failed {
            log: SERVER_STOPPED.to_owned(),
        }),
        State::Queued | State::Running => Step::Run,
        State::Ending | State::Ended => Step::Tell(end_of(row)),
    };
    let is_attempt = step == Step::Run;
    Ok(Claimed {
        hold: Hold {
            id: row.id,
            turn: row.turn + 1,
        },
        module,
        job: Job {
            id: JobId(row.id),
            kind,
            workspace: row.workspace_id.map(WorkspaceId),
            record: row.record,
            attempt: used + u32::from(is_attempt),
            queued_at: row.queued_at,
        },
        told: unsigned(row.told) + u32::from(!is_attempt),
        step,
        paused_since: row.paused_since,
    })
}

fn end_of(row: &Model) -> JobEnd {
    match row.ending {
        Some(Ending::PastLimit) => JobEnd::PastLimit,
        Some(Ending::Cancelled | Ending::Skipped) => JobEnd::Cancelled,
        Some(Ending::Failed) | None => JobEnd::Failed {
            log: row.log.clone().unwrap_or_default(),
        },
    }
}

fn set_end(change: &mut ActiveModel, end: &JobEnd) {
    change.state = ActiveValue::Set(State::Ending);
    let ending = match end {
        JobEnd::Failed { log } => {
            change.log = ActiveValue::Set(Some(readable(log)));
            Ending::Failed
        }
        JobEnd::PastLimit => Ending::PastLimit,
        JobEnd::Cancelled => Ending::Cancelled,
    };
    change.ending = ActiveValue::Set(Some(ending));
}

const fn word_of(waiting: WaitingFor) -> &'static str {
    match waiting {
        WaitingFor::Model => "model",
        WaitingFor::Internet => "internet",
    }
}

/// The column takes no zero bytes, and a result that cannot be written would run the job again.
pub(crate) fn readable(log: &str) -> String {
    let letters = log.chars().filter(|letter| *letter != '\0');
    letters.take(LOG_LENGTH).collect()
}

fn signed(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn unsigned(number: i32) -> u32 {
    u32::try_from(number).unwrap_or(0)
}

/// The tables of this crate, for the migrator.
#[must_use]
pub fn migration_set() -> MigrationSet {
    let jobs = "A server looks for work of every workspace at once. A row holds ids and states.";
    let tasks = "The turns of the installation's own clock.";
    let listed = |name: &'static str, reason: &str| {
        TableDecl::listed(TableName::from_static(name), NoPolicy::Installation, reason)
    };
    let tables = vec![
        listed("host_jobs", jobs).entity(Entity),
        listed("host_tasks", tasks).entity(clock_table::Entity),
    ];
    let migrations: fn() -> Vec<Box<dyn MigrationTrait>> = || {
        vec![
            Box::new(CreateJobs),
            Box::new(clock_table::CreateTasks),
            Box::new(IndexWhatRuns),
        ]
    };
    MigrationSet::of_host("jobs", migrations, tables)
}

struct CreateJobs;

impl MigrationName for CreateJobs {
    fn name(&self) -> &'static str {
        "m0001_jobs"
    }
}

#[async_trait]
impl MigrationTrait for CreateJobs {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut of_workspace = reference_to_workspace("host_jobs");
        let jobs = Table::create()
            .table(Entity)
            .col(pk_uuid(Column::Id))
            .col(text(Column::Module))
            .col(text(Column::Kind))
            .col(uuid_null(Column::WorkspaceId))
            .col(uuid_null(Column::Record))
            .col(text_null(Column::OnlyOne).unique_key())
            .col(text(Column::State))
            .col(timestamp_with_time_zone(Column::AvailableAt))
            .col(integer(Column::Turn))
            .col(integer(Column::Attempt))
            .col(integer(Column::Told))
            .col(timestamp_with_time_zone(Column::QueuedAt))
            .col(text_null(Column::WaitsFor))
            .col(timestamp_with_time_zone_null(Column::PausedSince))
            .col(text_null(Column::Ending))
            .col(text_null(Column::Log))
            .col(timestamp_with_time_zone_null(Column::EndedAt))
            .foreign_key(&mut of_workspace)
            .to_owned();
        manager.create_table(jobs).await?;
        let waiting = Index::create()
            .name("host_jobs_waiting")
            .table(Entity)
            .col(Column::AvailableAt)
            .col(Column::Id)
            .and_where(Column::State.ne(State::Ended))
            .to_owned();
        manager.create_index(waiting).await?;
        let by_workspace = Index::create()
            .name("host_jobs_by_workspace")
            .table(Entity)
            .col(Column::WorkspaceId)
            .to_owned();
        manager.create_index(by_workspace).await?;
        let by_record = Index::create()
            .name("host_jobs_by_record")
            .table(Entity)
            .col(Column::Record)
            .to_owned();
        manager.create_index(by_record).await
    }
}

/// Finds the few rows servers work on among all that wait for their time.
struct IndexWhatRuns;

impl MigrationName for IndexWhatRuns {
    fn name(&self) -> &'static str {
        "m0003_what_runs"
    }
}

#[async_trait]
impl MigrationTrait for IndexWhatRuns {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let running = Index::create()
            .name("host_jobs_running")
            .table(Entity)
            .col(Column::Module)
            .col(Column::Kind)
            .col(Column::WorkspaceId)
            .and_where(Column::State.eq(State::Running))
            .to_owned();
        manager.create_index(running).await
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::scope::TenantScope;
    use ever_pinler_db::testing::TestDatabase;
    use ever_pinler_test_utils::{CountedIds, test_clock, two_workspaces};

    use super::*;

    const HOLD: Duration = Duration::from_mins(1);

    #[tokio::test]
    async fn two_servers_that_see_the_same_row_do_not_both_get_it() {
        let database = TestDatabase::migrated([migration_set()]).await;
        let clock: Arc<dyn Clock> = Arc::new(test_clock());
        let ids: Arc<dyn IdGenerator> = Arc::new(CountedIds::default());
        let table = JobTable::new(database.app().await, clock, ids);
        let module = ModuleId::from_static("pins");
        let kind = JobKind::from_static("publish");
        let rule = KindRule {
            retry: RetrySchedule::USUAL,
            spends_money: false,
            in_a_workspace: None,
        };
        let wanted = Wanted::from([((module.clone(), kind.clone()), rule)]);
        let txn = table.db.plain_txn().await.expect("a transaction");
        let added = table.add(&txn, &module, NewJob::new(kind)).await;
        added.expect("the table answers").expect("a new job");
        txn.commit().await.expect("the job is there");

        // Without a lock both see it, as after a lock that was lost.
        let first = table.db.plain_txn().await.expect("a transaction");
        let second = table.db.plain_txn().await.expect("a transaction");
        let now = table.clock.now();
        let seen_by_first = due(&wanted, now).one(first.conn()).await;
        let seen_by_first = seen_by_first.expect("an answer").expect("the row");
        let seen_by_second = due(&wanted, now).one(second.conn()).await;
        let seen_by_second = seen_by_second.expect("an answer").expect("the row");
        assert_eq!(seen_by_first, seen_by_second);

        let taken = table.take(seen_by_first, &wanted, HOLD, &first).await;
        taken.expect("an answer").expect("the first one gets it");
        let late = table.take(seen_by_second, &wanted, HOLD, &second);
        let commit = async { first.commit().await.expect("the first one is done") };
        let (late, ()) = tokio::join!(late, commit);
        assert_eq!(late.expect("an answer"), None);
    }

    #[tokio::test]
    async fn a_migration_queues_the_one_job_its_module_would() {
        let database = TestDatabase::migrated([migration_set()]).await;
        let clock: Arc<dyn Clock> = Arc::new(test_clock());
        let ids: Arc<dyn IdGenerator> = Arc::new(CountedIds::default());
        let table = JobTable::new(database.app().await, clock, ids);
        let (module, kind) = (
            ModuleId::from_static("pins"),
            JobKind::from_static("publish"),
        );
        let workspace = two_workspaces()[0].id;
        let record = Uuid::from_u128(7);
        let records = format!("SELECT '{workspace}'::uuid, '{record}'::uuid");
        let owner = database.owner().await.txn().await.expect("a transaction");
        for _ in 0..2 {
            let manager = SchemaManager::new(owner.conn());
            let queued = crate::queue_about_each(&manager, &module, &kind, &records).await;
            queued.expect("queued");
        }
        owner.commit().await.expect("the job is there");

        let scope = TenantScope::for_workspace(workspace);
        let txn = table.db.tenant_txn(&scope).await.expect("a transaction");
        let found = Entity::find().all(txn.conn()).await.expect("the jobs");
        let [row] = found.as_slice() else {
            panic!("one job, not {found:?}");
        };
        assert_eq!((row.record, row.state), (Some(record), State::Queued));
        let again = NewJob::about(kind, record).key(record.to_string());
        let added = table.add(&txn, &module, again).await;
        assert_eq!(added.expect("the table answers"), None, "it is queued");
    }

    #[test]
    fn a_log_fits_into_its_column() {
        let long = "\0".to_owned() + &"\u{e9}".repeat(LOG_LENGTH + 1);
        assert_eq!(readable(&long), "\u{e9}".repeat(LOG_LENGTH));
    }
}
