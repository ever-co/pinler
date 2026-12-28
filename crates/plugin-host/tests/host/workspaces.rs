// SPDX-License-Identifier: Apache-2.0
//! The list of workspaces as a module works with it.

use std::sync::Arc;

use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_db::{DbErr, MigrationSet, workspaces};
use ever_pinler_module_api::{WorkspaceOrder, Workspaces};
use ever_pinler_plugin_host::{OpenWork, WorkspaceList, finish_order, migration_set, open_orders};
use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_test_utils::{CountedIds, test_clock, two_workspaces};

/// Those of the host, and the clock of the task an order wakes.
fn tables() -> [MigrationSet; 2] {
    [migration_set(), ever_pinler_jobs::migration_set()]
}

#[tokio::test]
async fn one_name_gives_one_workspace_however_many_ask() {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app().await;
    let ids = Arc::new(CountedIds::default());
    let list = WorkspaceList::new(db.clone(), Arc::new(test_clock()), ids);
    let name = WorkspaceName::from_static("cedar");
    assert_eq!(list.named(&name).await, Ok(None));
    let asked = || list.ensure(&name, WorkspaceKind::Personal);
    let (first, second, third) = tokio::join!(asked(), asked(), asked());
    let cedar = first.expect("a workspace");
    assert_eq!(cedar.kind, WorkspaceKind::Personal);
    assert_eq!(second.as_ref(), Ok(&cedar));
    assert_eq!(third.as_ref(), Ok(&cedar));
    assert_eq!(list.get(cedar.id).await, Ok(Some(cedar.clone())));
    let again = list.ensure(&name, WorkspaceKind::Team).await;
    assert_eq!(again, Ok(cedar), "the first kind stays");
}

#[tokio::test]
async fn orders_about_workspaces_come_with_the_transaction_of_the_module() {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app().await;
    let [acme, birch] = two_workspaces();
    let ids = Arc::new(CountedIds::default());
    let list = WorkspaceList::new(db.clone(), Arc::new(test_clock()), ids);
    let cedar = Workspace {
        id: WorkspaceId(CountedIds::nth(0xCED)),
        name: WorkspaceName::from_static("cedar"),
        kind: WorkspaceKind::Team,
    };
    let txn = db.plain_txn().await.expect("a transaction");
    for _ in 0..2 {
        let ensure = WorkspaceOrder::Ensure(cedar.clone());
        list.order(&txn, ensure).await.expect("a workspace");
    }
    let from = birch.id;
    let to = acme.id;
    let erase = list.order(&txn, WorkspaceOrder::Erase(cedar.id)).await;
    erase.expect("an order");
    let move_on = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    move_on.expect("an order");
    let orders = open_orders(&txn).await.expect("orders");
    let orders: Vec<_> = orders.iter().map(|order| order.work).collect();
    let expected = [OpenWork::Erase(cedar.id), OpenWork::Move { from, to }];
    assert_eq!(orders, expected);

    let namesake = Workspace {
        id: WorkspaceId(CountedIds::nth(0xDED)),
        ..cedar
    };
    let refused = list.order(&txn, WorkspaceOrder::Ensure(namesake)).await;
    assert!(refused.is_err(), "another workspace has this name");
}

fn sentence(refused: Result<(), DbErr>) -> String {
    refused.expect_err("a refusal").to_string()
}

#[tokio::test]
async fn only_the_target_of_an_open_move_awaits_one() {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app().await;
    let [acme, birch] = two_workspaces();
    let ids = Arc::new(CountedIds::default());
    let list = WorkspaceList::new(db.clone(), Arc::new(test_clock()), ids);
    let awaits = async || {
        let asked = tokio::try_join!(list.awaits_a_move(acme.id), list.awaits_a_move(birch.id));
        asked.expect("an answer")
    };
    assert_eq!(awaits().await, (false, false));
    let txn = db.plain_txn().await.expect("a transaction");
    let (from, to) = (acme.id, birch.id);
    let placed = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    placed.expect("an order");
    let orders = open_orders(&txn).await.expect("orders");
    txn.commit().await.expect("an order");
    assert_eq!(awaits().await, (false, true));

    let txn = db.plain_txn().await.expect("a transaction");
    assert_eq!(finish_order(&txn, orders[0].id, TEST_NOW).await, Ok(true));
    txn.commit().await.expect("the end of the order");
    assert_eq!(awaits().await, (false, false));
}

#[tokio::test]
async fn another_workspaces_owner_is_refused() {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app().await;
    let [acme, birch] = two_workspaces();
    let ids = Arc::new(CountedIds::default());
    let list = WorkspaceList::new(db.clone(), Arc::new(test_clock()), ids);
    let txn = db.tenant_txn(&TenantScope::for_workspace(acme.id)).await;
    let txn = txn.expect("a transaction");
    let erase = list.order(&txn, WorkspaceOrder::Erase(birch.id)).await;
    let only_its_own = "A module can erase or move only the workspace it works for.";
    assert!(sentence(erase).contains(only_its_own));
    let (from, to) = (birch.id, acme.id);
    let move_in = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    assert!(sentence(move_in).contains(only_its_own));
    let (from, to) = (acme.id, birch.id);
    let own = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    assert_eq!(own, Ok(()), "its own move");
    let orders = open_orders(&txn).await.expect("orders");
    assert_eq!(orders.len(), 1);
}

#[tokio::test]
async fn the_demo_and_the_workspace_of_this_computer_stay() {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app().await;
    let ids = Arc::new(CountedIds::default());
    let local = WorkspaceName::from_static("local");
    let list = WorkspaceList::new(db.clone(), Arc::new(test_clock()), ids).keeping(local.clone());
    let demo = Workspace {
        id: WorkspaceId(CountedIds::nth(0xDE)),
        name: WorkspaceName::from_static("demo"),
        kind: WorkspaceKind::Demo,
    };
    let txn = db.plain_txn().await.expect("a transaction");
    assert_eq!(workspaces::add(&txn, &demo, TEST_NOW).await, Ok(true));
    let this_computer = list.ensure(&local, WorkspaceKind::Operator).await;
    let this_computer = this_computer.expect("a workspace").id;
    let [acme, _] = two_workspaces();

    let reset = "The demo workspace is never erased or moved: reset the demo instead.";
    let erase = list.order(&txn, WorkspaceOrder::Erase(demo.id)).await;
    assert!(sentence(erase).contains(reset));
    let (from, to) = (demo.id, acme.id);
    let out_of = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    assert!(sentence(out_of).contains(reset));
    let (from, to) = (acme.id, demo.id);
    let into = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    assert!(sentence(into).contains(reset));

    let folder = "The workspace of this computer is never erased or moved: remove the data folder of Pinler instead.";
    let erase = list.order(&txn, WorkspaceOrder::Erase(this_computer)).await;
    assert!(sentence(erase).contains(folder));
    let (from, to) = (this_computer, acme.id);
    let out_of = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    assert!(sentence(out_of).contains(folder));
    let (from, to) = (acme.id, this_computer);
    let into = list.order(&txn, WorkspaceOrder::Move { from, to }).await;
    assert_eq!(into, Ok(()), "a move onto this computer");
    assert_eq!(open_orders(&txn).await.expect("orders").len(), 1);
}

#[tokio::test]
async fn a_demo_is_filled_on_order_one_order_at_a_time_and_nothing_else_is() {
    let database = TestDatabase::migrated(tables()).await;
    let db = database.app().await;
    let ids = Arc::new(CountedIds::default());
    let list = WorkspaceList::new(db.clone(), Arc::new(test_clock()), ids);
    let demo = Workspace {
        id: WorkspaceId(CountedIds::nth(0xDE)),
        name: WorkspaceName::from_static("demo"),
        kind: WorkspaceKind::Demo,
    };
    let txn = db.plain_txn().await.expect("a transaction");
    assert_eq!(workspaces::add(&txn, &demo, TEST_NOW).await, Ok(true));
    for _ in 0..2 {
        let fill = list.order(&txn, WorkspaceOrder::FillDemo(demo.id)).await;
        fill.expect("an order");
    }
    let orders = open_orders(&txn).await.expect("orders");
    let orders: Vec<_> = orders.iter().map(|order| order.work).collect();
    assert_eq!(orders, [OpenWork::FillDemo(demo.id)], "one waits already");

    let cedar = WorkspaceName::from_static("cedar");
    let team = list.ensure(&cedar, WorkspaceKind::Team).await;
    let team = team.expect("a workspace");
    let [gone, _] = two_workspaces();
    let only_the_demo = "Only a demo workspace is filled with the demo.";
    for other in [team.id, gone.id] {
        let fill = list.order(&txn, WorkspaceOrder::FillDemo(other)).await;
        assert!(sentence(fill).contains(only_the_demo));
    }
}
