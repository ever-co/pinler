// SPDX-License-Identifier: Apache-2.0
//! What the host asks of the module: its operations and tools fit together, no workspace sees the plan of another, and
//! its data goes with its workspace.

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TableName;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::Probe;
use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_module_api::{ExportSink, PlanError, module_problems};
use ever_pinler_plugin_api::Version;
use sea_orm::ActiveValue::Set;
use sea_orm::EntityTrait as _;

use super::*;
use crate::articles::{self, NewArticle};
use crate::attempts::{self, NewAttempt};
use crate::checks::Checks;
use crate::drafts::Draft;
use crate::headlines::{self, Page};
use crate::settings::{Choices, find, save};
use crate::site::{self, SiteChange};
use crate::tables::kinds::{ArticleEvent, ArticleOrigin, HeadlineOrigin, HeadlineState, SendState};
use crate::tables::{delivery, headline};
use crate::tool_attempts::{self, NewToolAttempt};
use crate::webhooks::{self, NewWebhook};

#[test]
fn the_module_fits_the_host() {
    let found = module_problems(&ContentModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

fn pace(count: i32) -> impl Fn(&mut Choices) {
    move |choices| choices.pace_count = count
}

/// One row in every table. The id of a row differs between two workspaces, as every id does.
pub(super) async fn fill(txn: &TenantTxn) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let project = ProjectId::from(workspace);
    save(txn, project, pace(2), TEST_NOW).await?;
    let change = SiteChange {
        address: Some(Some("https://slotwise.example.com/blog/{slug}".to_owned())),
        ..SiteChange::default()
    };
    let kept = site::save(txn, project, &change, "", TEST_NOW).await?;
    assert!(kept.is_ok(), "{kept:?}");
    let row = headline::ActiveModel {
        id: Set(workspace),
        workspace_id: Set(workspace),
        project_id: Set(project.uuid()),
        headline: Set("Price a haircut".to_owned()),
        slug: Set("price-a-haircut".to_owned()),
        text_key: Set("price a haircut".to_owned()),
        origin: Set(HeadlineOrigin::Added),
        state: Set(HeadlineState::Scheduled),
        prioritized: Set(false),
        scheduled_at: Set(Some(TEST_NOW)),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
        ..Default::default()
    };
    let insert = headline::Entity::insert(row);
    insert.exec_without_returning(txn.conn()).await?;
    let new = NewArticle {
        id: workspace,
        version: workspace,
        project,
        headline: workspace,
        language: "en".to_owned(),
        draft: article("Ask two salons."),
        checks: Checks::default(),
        origin: ArticleOrigin::Agent,
    };
    let kept = articles::create(txn, new, TEST_NOW).await?;
    let kept = kept.unwrap_or_else(|why| unreachable!("the article was not kept: {why:?}"));
    let attempt = NewToolAttempt {
        id: workspace,
        request: Some("one".to_owned()),
        writer: "test-writer".to_owned(),
        description: "A price calculator".to_owned(),
        height: None,
    };
    tool_attempts::queue(txn, &kept, attempt, TEST_NOW).await?;
    let headline = headlines::find(txn, project, workspace).await?;
    let attempt = NewAttempt {
        id: workspace,
        request: Some("one".to_owned()),
        writer: "test-writer".to_owned(),
    };
    if let Some(headline) = headline {
        attempts::queue(txn, &headline, attempt, TEST_NOW).await?;
    }
    fill_webhook(txn, project).await
}

/// A webhook of the project and what it heard about its article.
async fn fill_webhook(txn: &TenantTxn, project: ProjectId) -> Result<(), DbErr> {
    let workspace = txn.scope().workspace().uuid();
    let new = NewWebhook {
        id: workspace,
        url: "https://hooks.example.com/pinler".to_owned(),
        sealed_secret: vec![7],
    };
    webhooks::add(txn, project, new, TEST_NOW).await?;
    let row = delivery::ActiveModel {
        id: Set(workspace),
        workspace_id: Set(workspace),
        project_id: Set(project.uuid()),
        webhook_id: Set(workspace),
        article_id: Set(workspace),
        event: Set(ArticleEvent::Published),
        revision: Set(1),
        state: Set(SendState::Queued),
        attempts: Set(0),
        available_at: Set(TEST_NOW),
        created_at: Set(TEST_NOW),
        updated_at: Set(TEST_NOW),
        ..Default::default()
    };
    let insert = delivery::Entity::insert(row);
    insert.exec_without_returning(txn.conn()).await.map(drop)
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_tool_attempts_of_another() {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let [_, birch] = two_workspaces();
    let id = birch.id.uuid();
    let one = async |txn: &TenantTxn| tool_attempts::by_id(txn, id).await;
    probe.read("an attempt", one).await.expect("no leak");
    let of_request = async |txn: &TenantTxn| tool_attempts::of_request(txn, id, "one").await;
    let read = probe.read("the attempt of a request", of_request);
    read.await.expect("no leak");
    let latest = async |txn: &TenantTxn| tool_attempts::latest(txn, id).await;
    probe
        .read("the last attempt", latest)
        .await
        .expect("no leak");
    let begin = async |txn: &TenantTxn| tool_attempts::begin(txn, id, TEST_NOW).await;
    probe.write("the start", begin).await.expect("no leak");
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_attempts_of_another() {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let [_, birch] = two_workspaces();
    let id = birch.id.uuid();
    let one = async |txn: &TenantTxn| attempts::by_id(txn, id).await;
    probe.read("an attempt", one).await.expect("no leak");
    let of_request = async |txn: &TenantTxn| attempts::of_request(txn, id, "one").await;
    let read = probe.read("the attempt of a request", of_request);
    read.await.expect("no leak");
    let latest = async |txn: &TenantTxn| attempts::latest(txn, id).await;
    probe
        .read("the last attempt", latest)
        .await
        .expect("no leak");
    let begin = async |txn: &TenantTxn| attempts::begin(txn, id, TEST_NOW).await;
    probe.write("the start", begin).await.expect("no leak");
}

fn article(markdown: &str) -> Draft {
    Draft {
        title: "Price a haircut".to_owned(),
        slug: "price-a-haircut".to_owned(),
        meta_description: String::new(),
        markdown: markdown.to_owned(),
        sources: Vec::new(),
        cover: None,
        tool: None,
    }
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_articles_of_another() {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let [_, birch] = two_workspaces();
    let id = birch.id.uuid();
    let theirs = ProjectId::from(id);
    let one = async |txn: &TenantTxn| articles::find(txn, theirs, id).await;
    probe.read("an article", one).await.expect("no leak");
    let of_headline = async |txn: &TenantTxn| articles::of_headline(txn, theirs, id).await;
    let read = probe.read("the article of a headline", of_headline);
    read.await.expect("no leak");
    let list = async |txn: &TenantTxn| articles::list(txn, theirs, None, FIRST).await;
    probe.read("the articles", list).await.expect("no leak");
    let versions = async |txn: &TenantTxn| articles::versions(txn, id, FIRST).await;
    probe.read("the versions", versions).await.expect("no leak");
    let version = async |txn: &TenantTxn| articles::version(txn, id, 1).await;
    probe.read("a version", version).await.expect("no leak");
}

#[tokio::test]
async fn no_workspace_sees_or_changes_the_settings_of_another() {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let [_, birch] = two_workspaces();
    let theirs = ProjectId::from(birch.id.uuid());
    let asks = async |txn: &TenantTxn| find(txn, theirs).await;
    probe.read("the settings", asks).await.expect("no leak");
    let of_site = async |txn: &TenantTxn| site::find(txn, theirs).await;
    probe.read("the site", of_site).await.expect("no leak");
}

/// The first page of a list.
const FIRST: Page = Page {
    limit: 10,
    offset: 0,
};

#[tokio::test]
async fn no_workspace_sees_or_changes_the_headlines_of_another() {
    let database = TestDatabase::migrated(ContentModule.migrations()).await;
    let probe = Probe::start(&database, fill).await.expect("no leak");
    let [_, birch] = two_workspaces();
    let id = birch.id.uuid();
    let theirs = ProjectId::from(id);
    let one = async |txn: &TenantTxn| headlines::find(txn, theirs, id).await;
    probe.read("a headline", one).await.expect("no leak");
    let list = async |txn: &TenantTxn| headlines::list(txn, theirs, None, FIRST).await;
    probe.read("the headlines", list).await.expect("no leak");
    let queue = async |txn: &TenantTxn| headlines::queue(txn, theirs, FIRST).await;
    probe.read("the queue", queue).await.expect("no leak");
    let counts = async |txn: &TenantTxn| headlines::counts(txn, theirs).await;
    probe.read("the counts", counts).await.expect("no leak");
    let gate = async |txn: &TenantTxn| {
        let (_, gate) = headlines::gate(txn, theirs, None).await?;
        Ok(gate.refusal("Price a haircut", "price-a-haircut"))
    };
    probe.read("the gate", gate).await.expect("no leak");

    // The headline of the other workspace as nobody of this one can read it.
    let read = headline::Model {
        id,
        workspace_id: id,
        project_id: id,
        headline: "Price a haircut".to_owned(),
        slug: "price-a-haircut".to_owned(),
        text_key: "price a haircut".to_owned(),
        brief: None,
        keyword: None,
        origin: HeadlineOrigin::Added,
        state: HeadlineState::Scheduled,
        prioritized: false,
        scheduled_at: None,
        decided_at: None,
        evidence_run_id: None,
        evidence_kind: None,
        evidence_keyword: None,
        volume: None,
        difficulty: None,
        intent: None,
        competitor: None,
        competitor_position: None,
        score: None,
        source_kind: None,
        source_url: None,
        source_title: None,
        source_publisher: None,
        source_published_at: None,
        source_run_id: None,
        created_at: TEST_NOW,
        updated_at: TEST_NOW,
    };
    let decline = async |txn: &TenantTxn| {
        let values = headline::ActiveModel {
            state: Set(HeadlineState::Declined),
            ..Default::default()
        };
        headlines::change(txn, &read, values, TEST_NOW).await
    };
    probe.write("a decision", decline).await.expect("no leak");
}

/// Keeps what a workspace takes along.
#[derive(Default)]
pub(super) struct Taken(pub(super) Vec<(String, Value)>);

#[async_trait]
impl ExportSink for Taken {
    async fn row(&mut self, table: &TableName, row: Value) -> Result<(), PlanError> {
        self.0.push((table.to_string(), row));
        Ok(())
    }
}

#[tokio::test]
async fn the_plan_goes_with_its_workspace() {
    let server = server().await;
    let data = ContentModule.data_plan().expect("a plan");
    let cx = server.host.context(&ContentModule);
    let owner = server.database.owner().await;
    let [acme, birch] = two_workspaces().map(|workspace| workspace.id);
    let txn = cx.txn(&TenantScope::for_workspace(acme)).await;
    let txn = txn.expect("a transaction");
    fill(&txn).await.expect("rows");
    txn.commit().await.expect("kept");

    let export = async |of: WorkspaceId| {
        let txn = owner.txn().await.expect("a transaction");
        let mut taken = Taken::default();
        let exported = data.export(&cx, &txn, of, &mut taken).await;
        exported.expect("exported");
        let tables = taken.0.into_iter().map(|(table, _)| table);
        tables.collect::<Vec<String>>()
    };
    let every = [
        "content_settings",
        "content_headlines",
        "content_articles",
        "content_article_versions",
        "content_writing_jobs",
        "content_tool_jobs",
        "content_sites",
        "content_webhooks",
        "content_deliveries",
    ];
    assert_eq!(export(acme).await, every);

    let txn = owner.txn().await.expect("a transaction");
    data.relocate(&cx, &txn, acme, birch).await.expect("moved");
    txn.commit().await.expect("kept");
    assert_eq!(export(acme).await, Vec::<String>::new());
    assert_eq!(export(birch).await, every);

    let txn = owner.txn().await.expect("a transaction");
    data.erase(&cx, &txn, birch).await.expect("erased");
    txn.commit().await.expect("kept");
    assert_eq!(export(birch).await, Vec::<String>::new());
}
