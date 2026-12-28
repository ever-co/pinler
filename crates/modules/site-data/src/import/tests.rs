// SPDX-License-Identifier: Apache-2.0
//! The imports read the made-up source day by day, replace each day as a whole and stop on a refused account.

use std::sync::Arc;

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::{NamedWorkspaces, TestDatabase};
use ever_pinler_jobs::{Job, JobError, JobHandler as _, NewJob};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_site_source_api::fake::FakeSource;
use ever_pinler_site_source_api::{Day, Device, SearchRow, SearchType, SiteSource};
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{QueryOrder, QuerySelect};
use time::Date;

use super::{DailyImport, ImportDays, import_job};
use crate::SiteDataModule;
use crate::domain::days::Days;
use crate::store;
use crate::tables::days::{day_state, search_day, search_total, visit_day};
use crate::tables::kinds::{Channel, ConnectionState, Data, DayState, ImportKind, ImportState};
use crate::tables::setup::connection;
use crate::tables::tests::{Row, a_connection, database};
use crate::tables::work::import;

/// The made-up source, a host that offers it, and a connection of the first workspace that reads it.
struct Bench {
    database: TestDatabase,
    /// Fails the test when a statement of the module names no workspace.
    _statements: NamedWorkspaces,
    fake: FakeSource,
    host: TestHost,
    scope: TenantScope,
    connection: connection::Model,
}

impl Bench {
    async fn new() -> Self {
        let database = database().await;
        let fake = FakeSource::sample().expect("the sample");
        fake.set_today(Day(TEST_NOW.date()));
        let source: Arc<dyn SiteSource> = Arc::new(fake.clone());
        let (app, statements) = database.app_naming_workspaces().await;
        let host = TestHost::new(app).offer::<dyn SiteSource>(source);
        let scope = TenantScope::for_workspace(two_workspaces()[0].id);
        let txn = database
            .app()
            .await
            .tenant_txn(&scope)
            .await
            .expect("a transaction");
        let ids = Row::of(&txn, SystemIds.next(), SystemIds.next());
        let mut row = a_connection(&ids);
        row.state = Set(ConnectionState::FirstImport);
        let connection = row.insert(txn.conn()).await.expect("a connection");
        txn.commit().await.expect("kept");
        Self {
            database,
            _statements: statements,
            fake,
            host,
            scope,
            connection,
        }
    }

    fn cx(&self) -> ModuleContext {
        self.host.context(&SiteDataModule)
    }

    async fn txn(&self) -> TenantTxn {
        let app = self.database.app().await;
        app.tenant_txn(&self.scope).await.expect("a transaction")
    }

    /// Plans an import of the days from `newest` back to `oldest` days before today, and queues its job.
    async fn plan(&self, kind: ImportKind, data: Data, oldest: u32, newest: u32) -> import::Model {
        let today = Day(TEST_NOW.date());
        let days = Days {
            first: today.minus(oldest),
            last: today.minus(newest),
        };
        let cx = self.cx();
        let txn = self.txn().await;
        let connection = &self.connection;
        let planned =
            store::add_import(&txn, cx.ids(), connection, kind, data, days, cx.now()).await;
        let work = planned.expect("an import");
        cx.jobs()
            .add(&txn, import_job(&work))
            .await
            .expect("queued");
        txn.commit().await.expect("kept");
        work
    }

    /// The newest job queued, as the worker would hand it over.
    fn last_job(&self) -> Job {
        self.host.jobs().pop().expect("a job")
    }

    async fn run_import(&self) -> Result<(), JobError> {
        ImportDays.run(&self.cx(), &self.last_job()).await
    }

    async fn import(&self, id: Uuid) -> import::Model {
        let found = store::import(&self.txn().await, id).await.expect("read");
        found.expect("the import")
    }

    async fn connection(&self) -> connection::Model {
        let found = store::connection(&self.txn().await, self.connection.id).await;
        found.expect("read").expect("the connection")
    }

    async fn search_rows(&self, day: Day) -> Vec<search_day::Model> {
        search_day::Entity::find()
            .filter(search_day::Column::Day.eq(day.0))
            .order_by_asc(search_day::Column::Query)
            .all(self.txn().await.conn())
            .await
            .expect("rows")
    }
}

fn today() -> Day {
    Day(TEST_NOW.date())
}

#[tokio::test]
async fn a_first_import_reads_newest_first_in_steps_and_makes_the_connection_ready() {
    let bench = Bench::new().await;
    let work = bench.plan(ImportKind::First, Data::Search, 10, 1).await;
    bench.run_import().await.expect("seven days");
    let halfway = bench.import(work.id).await;
    assert_eq!(halfway.state, ImportState::Running);
    assert_eq!((halfway.days_done, halfway.days_total), (7, 10));
    assert_eq!(halfway.next_day, Some(today().minus(8).0), "newest first");
    assert_eq!(bench.host.jobs().len(), 2, "it queued itself for the rest");
    assert_eq!(bench.connection().await.state, ConnectionState::FirstImport);

    bench.run_import().await.expect("the last three days");
    let done = bench.import(work.id).await;
    assert_eq!(
        (done.state, done.days_done, done.next_day),
        (ImportState::Done, 10, None)
    );
    assert_eq!(bench.connection().await.state, ConnectionState::Ready);
    assert_eq!(bench.host.jobs().len(), 2, "nothing more to queue");
    let asked = bench.fake.asked();
    let first_days: Vec<&String> = asked
        .iter()
        .filter(|line| line.starts_with("search-day "))
        .take(1)
        .collect();
    assert_eq!(
        first_days,
        [&format!("search-day {} web", today().minus(1))]
    );
}

#[tokio::test]
async fn rows_off_the_site_are_dropped_and_totals_hold_the_hidden_queries() {
    let bench = Bench::new().await;
    bench.plan(ImportKind::First, Data::Search, 6, 6).await;
    bench.run_import().await.expect("one day");
    let day = today().minus(6);
    let rows = bench.search_rows(day).await;
    let pages: Vec<&str> = rows.iter().map(|row| row.page.as_str()).collect();
    assert!(
        !pages.contains(&"https://elsewhere.example.net/page"),
        "{pages:?}"
    );
    assert!(
        pages.contains(&"https://www.example.com/trail"),
        "a host below the site is kept"
    );
    let txn = bench.txn().await;
    let totals = search_total::Entity::find()
        .all(txn.conn())
        .await
        .expect("totals");
    let web = |search_type: &str| {
        let of_type = rows.iter().filter(|row| row.search_type == search_type);
        of_type.map(|row| row.clicks).sum::<i64>()
    };
    let total_clicks: i64 = totals
        .iter()
        .filter(|total| total.search_type == "web")
        .map(|total| total.clicks)
        .sum();
    assert!(
        total_clicks > web("web"),
        "the totals count the hidden queries"
    );
    let state = store::day_state(&txn, bench.connection.id, Data::Search, day).await;
    let state = state.expect("read").expect("a state");
    assert_eq!((state.state, state.settled), (DayState::Read, true));
    let fresh = today().minus(2);
    bench.plan(ImportKind::Repair, Data::Search, 2, 2).await;
    bench.run_import().await.expect("a fresh day");
    let fresh =
        store::day_state(&bench.txn().await, bench.connection.id, Data::Search, fresh).await;
    assert!(
        !fresh.expect("read").expect("a state").settled,
        "a recent day is not settled"
    );
}

/// A property may cover a domain while the project stands below it. The figures of its neighbours are not its own.
#[tokio::test]
async fn a_project_below_the_domain_of_a_property_keeps_only_its_own_figures() {
    let bench = Bench::new().await;
    let txn = bench.txn().await;
    let mut below: connection::ActiveModel = bench.connection.clone().into();
    below.site_host = Set("shop.example.com".to_owned());
    below.update(txn.conn()).await.expect("changed");
    txn.commit().await.expect("kept");
    let of = |page: &str, clicks: u64| SearchRow {
        query: "example shoes".into(),
        page: page.into(),
        country: "USA".into(),
        device: Device::Mobile,
        clicks,
        impressions: clicks * 10,
        position: 3.0,
    };
    let day = today().minus(6);
    let own = of("https://shop.example.com/shoes", 7);
    let rows = vec![own, of("https://example.com/shoes", 5_000)];
    bench.fake.set_search_rows(day, SearchType::Web, rows);
    bench
        .fake
        .set_search_rows(day, SearchType::Image, Vec::new());
    bench.plan(ImportKind::First, Data::Search, 6, 6).await;
    bench.run_import().await.expect("one day");
    let kept = bench.search_rows(day).await;
    assert_eq!((kept.len(), kept[0].clicks), (1, 7));
    let txn = bench.txn().await;
    let totals = search_total::Entity::find().all(txn.conn()).await;
    let clicks: i64 = totals.expect("totals").iter().map(|one| one.clicks).sum();
    assert!((7..100).contains(&clicks), "{clicks} with the hidden ones");

    bench.plan(ImportKind::First, Data::Visits, 6, 6).await;
    bench.run_import().await.expect("one day");
    let txn = bench.txn().await;
    let state = store::day_state(&txn, bench.connection.id, Data::Visits, day).await;
    let state = state.expect("read").expect("a state");
    let sentence =
        "This source cannot give the figures of shop.example.com apart from example.com.";
    assert_eq!(
        (state.state, state.reason.as_deref()),
        (DayState::Failed, Some(sentence)),
        "it names a page by its path, so nobody knows whose visits they are"
    );
}

#[tokio::test]
async fn reading_a_day_again_replaces_it_as_a_whole_and_an_empty_answer_keeps_it() {
    let bench = Bench::new().await;
    let day = today().minus(5);
    bench.plan(ImportKind::First, Data::Search, 5, 5).await;
    bench.run_import().await.expect("read");
    let before = bench.search_rows(day).await.len();
    assert!(before > 1);
    let one = SearchRow {
        query: "example shoes".into(),
        page: "https://example.com/shoes".into(),
        country: "USA".into(),
        device: Device::Mobile,
        clicks: 1,
        impressions: 10,
        position: 3.0,
    };
    bench.fake.set_search_rows(day, SearchType::Web, vec![one]);
    bench
        .fake
        .set_search_rows(day, SearchType::Image, Vec::new());
    for _ in 0..2 {
        bench.plan(ImportKind::Repair, Data::Search, 5, 5).await;
        bench.run_import().await.expect("read again");
    }
    let after = bench.search_rows(day).await;
    assert_eq!(after.len(), 1, "the day was replaced, and twice is once");
    assert_eq!(after[0].position_sum, 30.0);

    bench.fake.drop_day(day);
    bench.plan(ImportKind::Repair, Data::Search, 5, 5).await;
    bench.run_import().await.expect("read again");
    assert_eq!(
        bench.search_rows(day).await.len(),
        1,
        "a day the source no longer gives stays"
    );
}

#[tokio::test]
async fn a_refused_account_stops_the_connection_with_its_sentence() {
    let bench = Bench::new().await;
    let work = bench.plan(ImportKind::First, Data::Search, 10, 1).await;
    let sentence = "Google refused the saved Search Console sign-in. Connect it again.";
    bench.fake.refuse(Some(sentence));
    bench.run_import().await.expect("the job ends");
    let connection = bench.connection().await;
    assert_eq!(connection.state, ConnectionState::Refused);
    assert_eq!(connection.state_reason.as_deref(), Some(sentence));
    let stopped = bench.import(work.id).await;
    assert_eq!(
        (stopped.state, stopped.reason.as_deref()),
        (ImportState::Failed, Some(sentence))
    );
    assert_eq!(bench.search_rows(today().minus(1)).await.len(), 0);
}

#[tokio::test]
async fn a_busy_source_is_asked_again_later_and_keeps_what_was_read() {
    let bench = Bench::new().await;
    let work = bench.plan(ImportKind::First, Data::Search, 3, 1).await;
    bench.fake.set_busy(true);
    let failed = bench.run_import().await.expect_err("busy");
    assert!(
        matches!(failed, JobError::Retry { wait: Some(_), .. }),
        "{failed:?}"
    );
    let waiting = bench.import(work.id).await;
    assert_eq!(
        (waiting.days_done, waiting.state),
        (0, ImportState::Waiting)
    );
    bench.fake.set_busy(false);
    bench.run_import().await.expect("read");
    assert_eq!(bench.import(work.id).await.state, ImportState::Done);
}

#[tokio::test]
async fn visits_keep_their_measures_and_the_channel_of_their_source() {
    let bench = Bench::new().await;
    bench.plan(ImportKind::First, Data::Visits, 4, 4).await;
    bench.run_import().await.expect("one day");
    let txn = bench.txn().await;
    let mut rows = visit_day::Entity::find()
        .all(txn.conn())
        .await
        .expect("rows");
    rows.sort_by(|one, other| one.source.cmp(&other.source));
    let channels: Vec<(Option<&str>, Channel)> = rows
        .iter()
        .map(|row| (row.source.as_deref(), row.channel))
        .collect();
    assert_eq!(
        channels,
        [
            (Some("(direct)"), Channel::Direct),
            (Some("chatgpt.com"), Channel::Referral),
            (Some("google.com"), Channel::OrganicSearch),
            (Some("social.example.net"), Channel::Social),
            (Some("www.perplexity.ai"), Channel::Referral),
        ]
    );
    let shoes = &rows[2];
    assert_eq!(shoes.currency.as_deref(), Some("EUR"));
    assert!(shoes.sessions.is_some() && shoes.revenue_micros.is_some());
    let state = store::day_state(&txn, bench.connection.id, Data::Visits, today().minus(4)).await;
    assert_eq!(state.expect("read").expect("a state").row_count, 5);
}

#[tokio::test]
async fn the_daily_job_plans_the_open_days_of_each_kind_and_queues_tomorrow() {
    let bench = Bench::new().await;
    let txn = bench.txn().await;
    let mut ready: connection::ActiveModel = bench.connection.clone().into();
    ready.state = Set(ConnectionState::Ready);
    ready.update(txn.conn()).await.expect("ready");
    txn.commit().await.expect("kept");
    let cx = bench.cx();
    let txn = bench.txn().await;
    cx.jobs()
        .add(&txn, super::daily_job(bench.connection.id, TEST_NOW))
        .await
        .expect("queued");
    txn.commit().await.expect("kept");
    DailyImport
        .run(&cx, &bench.last_job())
        .await
        .expect("planned");

    let txn = bench.txn().await;
    let imports = import::Entity::find()
        .order_by_asc(import::Column::Data)
        .all(txn.conn())
        .await
        .expect("imports");
    let planned: Vec<(Data, ImportKind, Date, Date)> = imports
        .iter()
        .map(|work| (work.data, work.kind, work.from_day, work.to_day))
        .collect();
    let (first, last) = (today().minus(4).0, today().minus(1).0);
    assert_eq!(
        planned,
        [
            (Data::Search, ImportKind::Daily, first, last),
            (Data::Visits, ImportKind::Daily, first, last),
        ]
    );
    let jobs = bench.host.jobs();
    let next = jobs.last().expect("the next daily job");
    assert_eq!(next.record, Some(bench.connection.id));
    assert_eq!(jobs.len(), 4, "the daily job, two imports and tomorrow's");
    let open = store::has_open_import(&txn, bench.connection.id, Data::Search).await;
    assert!(open.expect("read"));
    let states = day_state::Entity::find()
        .limit(1)
        .all(txn.conn())
        .await
        .expect("states");
    assert_eq!(states.len(), 0, "planning reads nothing");
}

/// Marks every import done, as if each had read its days.
async fn finish_imports(bench: &Bench) {
    let txn = bench.txn().await;
    import::Entity::update_many()
        .col_expr(
            import::Column::State,
            sea_orm::sea_query::Expr::value(ImportState::Done),
        )
        .exec(txn.conn())
        .await
        .expect("done");
    txn.commit().await.expect("kept");
}

async fn daily_imports(bench: &Bench) -> usize {
    let txn = bench.txn().await;
    let found = import::Entity::find()
        .filter(import::Column::Kind.eq(ImportKind::Daily))
        .filter(import::Column::Data.eq(Data::Search))
        .all(txn.conn())
        .await;
    found.expect("imports").len()
}

#[tokio::test]
async fn a_clock_moved_over_three_days_gives_one_daily_import_a_day() {
    let bench = Bench::new().await;
    let cx = bench.cx();
    let txn = bench.txn().await;
    let first = super::daily_job(bench.connection.id, cx.now());
    cx.jobs().add(&txn, first).await.expect("queued");
    txn.commit().await.expect("kept");
    for day in 1..=3 {
        let daily = bench.host.jobs().into_iter().rev();
        let mut daily = daily.filter(|job| job.kind == super::DAILY);
        let job = daily.next().expect("the daily job");
        DailyImport.run(&cx, &job).await.expect("planned");
        assert_eq!(daily_imports(&bench).await, day);
        finish_imports(&bench).await;
        bench.host.clock().advance(time::Duration::DAY);
    }
}

#[tokio::test]
async fn a_second_chain_of_daily_jobs_ends_itself() {
    let bench = Bench::new().await;
    let cx = bench.cx();
    let txn = bench.txn().await;
    cx.jobs()
        .add(&txn, super::daily_job(bench.connection.id, cx.now()))
        .await
        .expect("queued");
    txn.commit().await.expect("kept");
    DailyImport
        .run(&cx, &bench.last_job())
        .await
        .expect("planned");
    finish_imports(&bench).await;
    bench.host.clock().advance(time::Duration::hours(5));
    let jobs_before = bench.host.jobs().len();
    let txn = bench.txn().await;
    let second = NewJob::about(super::DAILY, bench.connection.id).key("another chain");
    cx.jobs().add(&txn, second).await.expect("queued");
    txn.commit().await.expect("kept");
    DailyImport
        .run(&cx, &bench.last_job())
        .await
        .expect("ended");
    assert_eq!(
        daily_imports(&bench).await,
        1,
        "the second chain planned nothing"
    );
    assert_eq!(
        bench.host.jobs().len(),
        jobs_before + 1,
        "and queued no next job of its own"
    );
}
