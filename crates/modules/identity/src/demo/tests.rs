// SPDX-License-Identifier: Apache-2.0
use std::collections::HashMap;

use ever_pinler_core::env::Env;
use ever_pinler_core::principal::Workspace;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{DataPlan as _, Module as _};
use ever_pinler_test_utils::TEST_NOW;
use sea_orm::ActiveModelTrait as _;
use sea_orm::ActiveValue::Set;
use sea_orm::prelude::Uuid;
use time::OffsetDateTime;

use super::*;
use crate::IdentityModule;
use crate::data::DemoState;

const DEMO_ON: [(&str, &str); 3] = [
    ("PINLER_DEMO", "true"),
    (
        "PINLER_DEMO_SECRET",
        "made-up-demo-secret-of-the-golden-files-0",
    ),
    ("PINLER_DEMO_RESET_HOURS", "24"),
];

async fn host(database: &TestDatabase, settings: &[(&str, &str)]) -> TestHost {
    let mut values = vec![
        (
            "PINLER_AUTH_SECRET",
            "made-up-sign-in-secret-of-the-tests-00",
        ),
        ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test"),
        ("PINLER_AUTH_EMAIL_FROM", "Pinler <local@example.test>"),
    ];
    values.extend_from_slice(settings);
    let values = values.iter();
    let values: HashMap<String, String> = values
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let env = Env::from_source(values).declared(&IdentityModule.manifest().env);
    TestHost::new(database.app().await)
        .env(env.expect("the settings"))
        .public_url("https://app.example.test".parse().expect("an address"))
}

/// The workspaces of the three roles, as the server makes them at start.
async fn demo_workspaces(cx: &ModuleContext, kind: WorkspaceKind) -> Vec<Workspace> {
    let mut made = Vec::new();
    for role in &DEMO_ROLES {
        let workspace = cx.workspaces().ensure(&role.workspace, kind).await;
        made.push(workspace.expect("a workspace"));
    }
    made
}

async fn filled_at(cx: &ModuleContext, workspace: &Workspace, at: OffsetDateTime) {
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let state = demo_state::ActiveModel {
        workspace_id: Set(workspace.id.uuid()),
        filled_at: Set(at),
    };
    state.insert(txn.conn()).await.expect("a fill time");
    txn.commit().await.expect("kept");
}

async fn fill(cx: &ModuleContext, workspace: &Workspace) {
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let filled = DemoState.demo(cx, &txn, workspace).await;
    filled.expect("the demo plan");
    txn.commit().await.expect("kept");
}

async fn fill_times(cx: &ModuleContext) -> Vec<(Uuid, OffsetDateTime)> {
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let states = demo_state::Entity::find().all(txn.conn()).await;
    let states = states.expect("the fill times").into_iter();
    let mut times: Vec<_> = states
        .map(|state| (state.workspace_id, state.filled_at))
        .collect();
    times.sort_unstable();
    times
}

/// T848: a workspace is due once the hours between resets have passed since its last fill, or when it was never filled.
/// After the fill it waits for the next interval.
#[tokio::test]
async fn a_turn_asks_to_fill_each_workspace_of_the_demo_that_is_due() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let host = host(&database, &DEMO_ON).await;
    let cx = host.context(&IdentityModule);
    let made = demo_workspaces(&cx, WorkspaceKind::Demo).await;
    let [lead, strategist, founder] = <[Workspace; 3]>::try_from(made).expect("three roles");
    filled_at(&cx, &lead, TEST_NOW - Duration::DAY).await;
    let lately = TEST_NOW - Duration::DAY + Duration::SECOND;
    filled_at(&cx, &strategist, lately).await;

    order_fills(&cx).await.expect("a turn");
    let expected = [
        WorkspaceOrder::FillDemo(lead.id),
        WorkspaceOrder::FillDemo(founder.id),
    ];
    assert_eq!(host.orders(), expected);

    fill(&cx, &lead).await;
    fill(&cx, &founder).await;
    order_fills(&cx).await.expect("a turn");
    assert_eq!(host.orders(), expected, "both wait for the next interval");
    host.clock().advance(Duration::SECOND);
    order_fills(&cx).await.expect("a turn");
    let mut expected = expected.to_vec();
    expected.push(WorkspaceOrder::FillDemo(strategist.id));
    assert_eq!(host.orders(), expected);
}

#[tokio::test]
async fn nothing_is_filled_where_the_demo_is_off_or_a_name_holds_another_workspace() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let off = host(&database, &[]).await;
    let cx = off.context(&IdentityModule);
    demo_workspaces(&cx, WorkspaceKind::Operator).await;
    order_fills(&cx).await.expect("a turn");
    assert_eq!(off.orders(), []);

    let on = host(&database, &DEMO_ON).await;
    let cx = on.context(&IdentityModule);
    order_fills(&cx).await.expect("a turn");
    assert_eq!(on.orders(), [], "the operator named these workspaces");
}

/// The demo plan of this module writes the time of each fill down in the transaction of the fill.
#[tokio::test]
async fn a_fill_writes_down_when_it_was_done() {
    let database = TestDatabase::migrated(IdentityModule.migrations()).await;
    let host = host(&database, &DEMO_ON).await;
    let cx = host.context(&IdentityModule);
    let workspaces = demo_workspaces(&cx, WorkspaceKind::Demo).await;
    let founder = &workspaces[2];
    fill(&cx, founder).await;
    assert_eq!(fill_times(&cx).await, [(founder.id.uuid(), TEST_NOW)]);
    host.clock().advance(Duration::HOUR);
    fill(&cx, founder).await;
    let later = TEST_NOW + Duration::HOUR;
    assert_eq!(fill_times(&cx).await, [(founder.id.uuid(), later)]);

    let txn = cx.db().plain_txn().await.expect("a transaction");
    let forgotten = DemoState.demo(&cx, &txn, &workspaces[0]).await;
    forgotten.expect("the demo plan");
    txn.rollback().await.expect("undone");
    let kept = fill_times(&cx).await;
    assert_eq!(kept.len(), 1, "a fill that was undone wrote nothing");
}
