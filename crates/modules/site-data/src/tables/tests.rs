// SPDX-License-Identifier: Apache-2.0

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule};
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::Module as _;
use ever_pinler_social_source_api::Post;
use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use time::macros::date;

use super::days::{day_state, search_day, search_total, visit_day};
use super::kinds::{
    AskedBy, Channel, ConnectionState, Data, DayState, ImportKind, ImportState, IndexState,
    QuotaKind,
};
use super::setup::{brand_term, connection};
use super::work::{import, index_state, quota_day};
use crate::SiteDataModule;
use crate::social::store as social;

pub(crate) async fn database() -> TestDatabase {
    TestDatabase::migrated(SiteDataModule.migrations()).await
}

pub(crate) async fn first_workspace(database: &TestDatabase) -> TenantTxn {
    let scope = TenantScope::for_workspace(two_workspaces()[0].id);
    let txn = database.app().await.tenant_txn(&scope).await;
    txn.expect("a transaction")
}

/// What every row carries: a new id, the workspace of the transaction, its project and connection.
pub(crate) struct Row {
    pub(crate) id: Uuid,
    pub(crate) workspace: Uuid,
    pub(crate) project: Uuid,
    pub(crate) connection: Uuid,
}

impl Row {
    pub(crate) fn of(txn: &TenantTxn, project: Uuid, connection: Uuid) -> Self {
        Self {
            id: SystemIds.next(),
            workspace: txn.scope().workspace().uuid(),
            project,
            connection,
        }
    }
}

pub(crate) fn a_connection(row: &Row) -> connection::ActiveModel {
    connection::ActiveModel {
        id: Set(row.connection),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        site_host: Set("example.com".to_owned()),
        plugin_id: Set("ever.site-source.fake".to_owned()),
        account_id: Set(None),
        property: Set("sc-domain:example.com".to_owned()),
        property_label: Set("example.com".to_owned()),
        scope_kind: Set("domain".to_owned()),
        scope_value: Set("example.com".to_owned()),
        gives_search: Set(true),
        gives_visits: Set(true),
        gives_index: Set(true),
        engine: Set(Some("example".to_owned())),
        state: Set(ConnectionState::Ready),
        state_reason: Set(None),
        revision: Set(0),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_search_day(row: &Row) -> search_day::ActiveModel {
    search_day::ActiveModel {
        id: Set(row.id),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        connection_id: Set(row.connection),
        day: Set(date!(2026 - 02 - 20)),
        search_type: Set("web".to_owned()),
        query: Set("example shoes".to_owned()),
        page: Set("https://example.com/shoes".to_owned()),
        country: Set("USA".to_owned()),
        device: Set("mobile".to_owned()),
        clicks: Set(30),
        impressions: Set(500),
        position_sum: Set(1300.0),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

pub(crate) fn a_visit_day(row: &Row) -> visit_day::ActiveModel {
    visit_day::ActiveModel {
        id: Set(row.id),
        workspace_id: Set(row.workspace),
        project_id: Set(row.project),
        connection_id: Set(row.connection),
        day: Set(date!(2026 - 02 - 20)),
        page: Set("/shoes".to_owned()),
        channel: Set(Channel::AnswerEngine),
        source_channel: Set(Some("Referral".to_owned())),
        source: Set(Some("chatgpt.com".to_owned())),
        sessions: Set(Some(14)),
        users: Set(Some(12)),
        key_events: Set(None),
        revenue_micros: Set(Some(40_000_000)),
        currency: Set(Some("EUR".to_owned())),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
}

/// A connection with one row in every other table. Its id.
pub(crate) async fn add_rows(txn: &TenantTxn) -> Result<Uuid, DbErr> {
    let conn = txn.conn();
    let (project, connection) = (SystemIds.next(), SystemIds.next());
    let row = || Row::of(txn, project, connection);
    a_connection(&row()).insert(conn).await?;
    add_day_rows(txn, &row).await?;
    add_work_rows(txn, &row).await?;
    add_social_rows(txn, project).await?;
    Ok(connection)
}

async fn add_social_rows(txn: &TenantTxn, project: Uuid) -> Result<(), DbErr> {
    let profile = social::add(txn, &SystemIds, project, "x", "example", None, TEST_NOW)
        .await?
        .expect("a new project");
    social::record(txn, &SystemIds, &profile, TEST_NOW).await?;
    let post = Post {
        id: "sample".to_owned(),
        url: "https://example.com/sample".to_owned(),
        text: "One public post".to_owned(),
        published: TEST_NOW,
        views: Some(5),
        ..Post::default()
    };
    social::upsert(txn, &SystemIds, &profile, &post, None, TEST_NOW).await?;
    social::set_daily_cents(txn, &SystemIds, TEST_NOW, 5).await?;
    assert!(social::reserve(txn, &SystemIds, TEST_NOW, 250).await?);
    Ok(())
}

/// One row of every table of days.
async fn add_day_rows(txn: &TenantTxn, row: &impl Fn() -> Row) -> Result<(), DbErr> {
    let conn = txn.conn();
    let Row {
        project,
        connection,
        ..
    } = row();
    let state = row();
    day_state::ActiveModel {
        id: Set(state.id),
        workspace_id: Set(state.workspace),
        connection_id: Set(connection),
        data: Set(Data::Search),
        day: Set(date!(2026 - 02 - 20)),
        state: Set(DayState::Read),
        settled: Set(true),
        row_count: Set(1),
        attempts: Set(1),
        read_at: Set(Some(TEST_NOW)),
        reason: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    a_search_day(&row()).insert(conn).await?;
    let total = row();
    search_total::ActiveModel {
        id: Set(total.id),
        workspace_id: Set(total.workspace),
        project_id: Set(project),
        connection_id: Set(connection),
        day: Set(date!(2026 - 02 - 20)),
        search_type: Set("web".to_owned()),
        country: Set("USA".to_owned()),
        device: Set("mobile".to_owned()),
        clicks: Set(32),
        impressions: Set(530),
        position_sum: Set(1900.0),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    a_visit_day(&row()).insert(conn).await?;
    Ok(())
}

/// One row of every table of work, and a brand term.
async fn add_work_rows(txn: &TenantTxn, row: &impl Fn() -> Row) -> Result<(), DbErr> {
    let conn = txn.conn();
    let Row {
        project,
        connection,
        ..
    } = row();
    let checked = row();
    index_state::ActiveModel {
        id: Set(checked.id),
        workspace_id: Set(checked.workspace),
        project_id: Set(project),
        connection_id: Set(connection),
        page: Set("https://example.com/shoes".to_owned()),
        state: Set(IndexState::Indexed),
        verdict: Set(Some("PASS".to_owned())),
        coverage: Set(Some("Submitted and indexed".to_owned())),
        last_crawl_at: Set(Some(TEST_NOW)),
        report_link: Set(Some("https://search.example.com/inspect".to_owned())),
        checked_at: Set(Some(TEST_NOW)),
        next_check_at: Set(None),
        asked_by: Set(AskedBy::Person),
        reason: Set(None),
        attempts: Set(1),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let quota = row();
    quota_day::ActiveModel {
        id: Set(quota.id),
        workspace_id: Set(quota.workspace),
        connection_id: Set(connection),
        day: Set(date!(2026 - 03 - 02)),
        kind: Set(QuotaKind::Inspect),
        used: Set(5),
        used_by_people: Set(1),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let work = row();
    import::ActiveModel {
        id: Set(work.id),
        workspace_id: Set(work.workspace),
        connection_id: Set(connection),
        kind: Set(ImportKind::First),
        data: Set(Data::Search),
        from_day: Set(date!(2024 - 11 - 01)),
        to_day: Set(date!(2026 - 03 - 01)),
        next_day: Set(Some(date!(2026 - 02 - 19))),
        state: Set(ImportState::Running),
        days_done: Set(10),
        days_total: Set(486),
        reason: Set(None),
        started_at: Set(Some(TEST_NOW)),
        finished_at: Set(None),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    let term = row();
    brand_term::ActiveModel {
        id: Set(term.id),
        workspace_id: Set(term.workspace),
        project_id: Set(project),
        term: Set("Example".to_owned()),
        term_key: Set("example".to_owned()),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
    }
    .insert(conn)
    .await?;
    Ok(())
}

#[tokio::test]
async fn no_workspace_sees_the_rows_of_another() {
    let database = database().await;
    let fill = async |txn: &TenantTxn| add_rows(txn).await.map(drop);
    Probe::start(&database, fill).await.expect("no leak");
}

#[tokio::test]
async fn the_database_refuses_a_connection_that_is_none() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    let with = |change: fn(&mut connection::ActiveModel)| {
        let mut row = a_connection(&Row::of(&txn, project, SystemIds.next()));
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (
            with(|row| row.property = Set(String::new())),
            Some("property"),
        ),
        (
            with(|row| row.site_host = Set("Example.com".to_owned())),
            Some("site_host"),
        ),
        (
            with(|row| row.scope_kind = Set("everything".to_owned())),
            Some("scope_kind"),
        ),
        (
            with(|row| {
                row.gives_search = Set(false);
                row.gives_visits = Set(false);
                row.gives_index = Set(false);
            }),
            Some("gives"),
        ),
        (
            with(|row| row.engine = Set(Some(String::new()))),
            Some("engine"),
        ),
        (with(|row| row.revision = Set(-1)), Some("revision")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("site_data_connections_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_a_search_row_that_is_none() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    let connection = SystemIds.next();
    let parent = a_connection(&Row::of(&txn, project, connection));
    parent.insert(txn.conn()).await.expect("a connection");
    let with = |change: fn(&mut search_day::ActiveModel)| {
        let mut row = a_search_day(&Row::of(&txn, project, connection));
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (with(|row| row.query = Set(String::new())), None),
        (with(|row| row.country = Set(String::new())), None),
        (with(|row| row.query = Set("q".repeat(2001))), Some("query")),
        (
            with(|row| row.page = Set("/shoes".to_owned())),
            Some("page"),
        ),
        (
            with(|row| row.country = Set("us".to_owned())),
            Some("country"),
        ),
        (
            with(|row| row.device = Set("watch".to_owned())),
            Some("device"),
        ),
        (
            with(|row| row.search_type = Set("maps".to_owned())),
            Some("search_type"),
        ),
        (with(|row| row.clicks = Set(501)), Some("clicks_shown")),
        (
            with(|row| row.position_sum = Set(499.0)),
            Some("position_sum"),
        ),
        (with(|row| row.clicks = Set(-1)), Some("clicks")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("site_data_search_days_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_database_refuses_a_visit_row_that_is_none() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let project = SystemIds.next();
    let connection = SystemIds.next();
    let parent = a_connection(&Row::of(&txn, project, connection));
    parent.insert(txn.conn()).await.expect("a connection");
    let with = |change: fn(&mut visit_day::ActiveModel)| {
        let mut row = a_visit_day(&Row::of(&txn, project, connection));
        change(&mut row);
        row
    };
    let cases = [
        (with(|_| {}), None),
        (
            with(|row| {
                row.revenue_micros = Set(None);
                row.currency = Set(None);
            }),
            None,
        ),
        (with(|row| row.currency = Set(None)), Some("currency")),
        (
            with(|row| row.currency = Set(Some("eur".to_owned()))),
            Some("currency"),
        ),
        (with(|row| row.sessions = Set(Some(-1))), Some("sessions")),
        (with(|row| row.page = Set(String::new())), Some("page")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        let rule = rule.map(|one| format!("site_data_visit_days_{one}"));
        assert_eq!(broken_rule(&txn, row).await, rule, "{shown}");
    }
}

#[tokio::test]
async fn the_rows_of_a_connection_go_with_it() {
    let database = database().await;
    let txn = first_workspace(&database).await;
    let connection = add_rows(&txn).await.expect("the rows");
    let gone = connection::Entity::delete_by_id(connection)
        .exec(txn.conn())
        .await;
    assert_eq!(gone.expect("removed").rows_affected, 1);
    let searches = search_day::Entity::find().count(txn.conn()).await;
    let imports = import::Entity::find().count(txn.conn()).await;
    let terms = brand_term::Entity::find().count(txn.conn()).await;
    assert_eq!(
        (
            searches.expect("counted"),
            imports.expect("counted"),
            terms.expect("counted")
        ),
        (0, 0, 1),
        "the brand terms belong to the project, not to the connection"
    );
}
