// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::env::Env;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::{Probe, TestDatabase, broken_rule};
use ever_pinler_db::{Db, TableDecl, TenantTxn};
use ever_pinler_http::Operations;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module as _, module_problems};
use ever_pinler_plugin_api::Version;
use ever_pinler_test_utils::{
    TEST_NOW, call_in, differences_to_old, misplaced_columns, old_operations, operator_of,
    two_workspaces,
};
use ever_pinler_usage_api::{MonthView, Reserve, Usage};
use sea_orm::ActiveValue::Set;
use serde_json::{Value, json};
use time::Duration;

use crate::UsageModule;
use crate::limits::SETTING;
use crate::months::{self, ActiveModel, month_of};

struct World {
    database: TestDatabase,
    db: Db,
    host: TestHost,
}

async fn world(limits: &str) -> World {
    let database = TestDatabase::migrated(UsageModule.migrations()).await;
    let db = database.app().await;
    let values = HashMap::from([(SETTING.to_owned(), limits.to_owned())]);
    let env = Env::from_source(values).declared(&UsageModule.manifest().env);
    let host = TestHost::new(db.clone()).env(env.expect("the setting"));
    World { database, db, host }
}

impl World {
    fn usage(&self) -> Arc<dyn Usage> {
        self.host.service::<dyn Usage>(&UsageModule)
    }

    async fn begin(&self, workspace: &Workspace) -> TenantTxn {
        let scope = TenantScope::for_workspace(workspace.id);
        self.db.tenant_txn(&scope).await.expect("a transaction")
    }

    async fn reserve(&self, workspace: &Workspace, units: u64) -> bool {
        let txn = self.begin(workspace).await;
        let asked = Reserve { units };
        let answer = self.usage().reserve(&call_in(workspace), &txn, asked).await;
        txn.commit().await.expect("what was done is kept");
        answer.expect("an answer")
    }

    async fn month(&self, workspace: &Workspace) -> MonthView {
        let answer = self.usage().month(&call_in(workspace), Nothing {}).await;
        answer.expect("a month")
    }
}

#[tokio::test]
async fn a_run_reserves_its_units_while_they_fit() {
    let world = world(r#"{"acme":10}"#).await;
    let [acme, birch] = two_workspaces();
    let month = month_of(TEST_NOW);
    assert_eq!(
        world.month(&acme).await,
        MonthView::of(&month, 0, 0, Some(10))
    );
    assert!(world.reserve(&acme, 1).await);
    assert!(world.reserve(&acme, 8).await);
    assert!(!world.reserve(&acme, 2).await, "9 of 10 are gone");
    assert!(world.reserve(&acme, 1).await);
    assert!(!world.reserve(&acme, 1).await, "nothing is left");
    assert!(!world.reserve(&acme, 11).await, "more than a month holds");
    assert_eq!(
        world.month(&acme).await,
        MonthView::of(&month, 3, 7, Some(10))
    );
    assert!(world.reserve(&birch, 500).await, "no limit, no refusal");
    assert_eq!(
        world.month(&birch).await,
        MonthView::of(&month, 1, 499, None)
    );
}

#[tokio::test]
async fn a_new_month_begins_with_nothing_used() {
    let world = world(r#"{"*":1}"#).await;
    let [acme, _] = two_workspaces();
    assert!(world.reserve(&acme, 1).await);
    assert!(!world.reserve(&acme, 1).await);
    world.host.clock().advance(Duration::days(32));
    assert!(world.reserve(&acme, 1).await);
}

#[tokio::test]
async fn what_a_run_reserved_is_free_again_when_it_did_not_start() {
    let world = world(r#"{"*":1}"#).await;
    let [acme, _] = two_workspaces();
    let txn = world.begin(&acme).await;
    let asked = Reserve { units: 1 };
    let answer = world.usage().reserve(&call_in(&acme), &txn, asked).await;
    assert_eq!(answer, Ok(true));
    txn.rollback().await.expect("undone");
    assert!(world.reserve(&acme, 1).await);
}

/// Eight runs start at the same time under a limit of three.
#[tokio::test]
async fn runs_started_together_never_pass_the_limit() {
    let world = world(r#"{"*":3}"#).await;
    let [acme, _] = two_workspaces();
    let one = || world.reserve(&acme, 1);
    let answers = tokio::join!(one(), one(), one(), one(), one(), one(), one(), one());
    let fits: [bool; 8] = answers.into();
    assert_eq!(fits.into_iter().filter(|fits| *fits).count(), 3);
    assert_eq!(world.month(&acme).await.remaining, Some(0));
}

#[tokio::test]
async fn a_transaction_of_another_workspace_reserves_nothing() {
    let world = world("").await;
    let [acme, birch] = two_workspaces();
    let txn = world.begin(&birch).await;
    let asked = Reserve { units: 1 };
    let answer = world.usage().reserve(&call_in(&acme), &txn, asked).await;
    assert_eq!(answer.expect_err("refused").code, "other_workspace");
    let nothing = Reserve { units: 0 };
    let answer = world.usage().reserve(&call_in(&birch), &txn, nothing).await;
    assert_eq!(answer.expect_err("refused").code, "out_of_range");
}

#[tokio::test]
async fn the_operation_answers_the_month_as_the_old_one_did() {
    let world = world(r#"{"*":5}"#).await;
    let [acme, birch] = two_workspaces();
    assert!(world.reserve(&acme, 2).await);
    let ask = async |workspace: &Workspace| -> Value {
        let request = Request::get("/v1/usage").body(Body::empty());
        let caller = operator_of(workspace);
        let request = request.expect("a request");
        let answer = world.host.send(&UsageModule, Some(&caller), request).await;
        assert_eq!(answer.status(), StatusCode::OK);
        let body = to_bytes(answer.into_body(), 10_000).await.expect("a body");
        serde_json::from_slice(&body).expect("JSON")
    };
    let month = month_of(TEST_NOW);
    assert_eq!(
        ask(&acme).await,
        json!({"month": month, "meteredRuns": 1, "reservedUnits": 2, "limit": 5, "remaining": 3})
    );
    assert_eq!(
        ask(&birch).await,
        json!({"month": month, "meteredRuns": 0, "reservedUnits": 0, "limit": 5, "remaining": 5})
    );
}

#[test]
fn the_operation_and_its_tool_are_declared_as_before() {
    let (_, document, problems) = UsageModule.router().into_parts();
    assert_eq!(problems, Vec::<String>::new());
    let mut old = old_operations("024");
    old.retain(|one| one.id == "tenantUsage");
    assert_eq!(old.len(), 1);
    let written = serde_json::to_value(&document).expect("a document");
    assert_eq!(differences_to_old(&written, &old), Vec::<String>::new());
    let declared = Operations::of(&document, None);
    assert_eq!(declared.iter().count(), 1);
}

#[test]
fn the_module_fits_together() {
    let found = module_problems(&UsageModule, &Version::new(0, 1, 0));
    assert_eq!(found, Vec::<String>::new());
}

fn a_month(txn: &TenantTxn, month: &str, runs: i64) -> ActiveModel {
    ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        month: Set(month.to_owned()),
        metered_runs: Set(runs),
        additional_units: Set(0),
    }
}

#[tokio::test]
async fn no_workspace_sees_the_months_of_another() {
    let world = world("").await;
    let fill = async |txn: &TenantTxn| months::reserve(txn, "2026-12", 1, 9).await.map(drop);
    Probe::start(&world.database, fill).await.expect("no leak");
}

#[tokio::test]
async fn the_database_refuses_what_is_no_month() {
    let world = world("").await;
    let [acme, _] = two_workspaces();
    let txn = world.begin(&acme).await;
    let cases = [
        (a_month(&txn, "2026-12", 0), None),
        (a_month(&txn, "2026-13", 0), Some("usage_months_month")),
        (a_month(&txn, "2026-1", 0), Some("usage_months_month")),
        (a_month(&txn, "2026-11", -1), Some("usage_months_counts")),
    ];
    for (row, rule) in cases {
        let shown = format!("{row:?}");
        assert_eq!(broken_rule(&txn, row).await.as_deref(), rule, "{shown}");
    }
}

/// A month both workspaces used counts what both reserved, and nothing stays behind.
#[tokio::test]
async fn the_months_of_a_workspace_move_with_it() {
    let world = world("").await;
    let [acme, birch] = two_workspaces();
    assert!(world.reserve(&acme, 3).await);
    assert!(world.reserve(&birch, 2).await);
    world.host.clock().advance(Duration::days(32));
    assert!(world.reserve(&acme, 4).await);
    let txn = world.database.owner().await.txn().await;
    let txn = txn.expect("a transaction");
    let moved = months::relocate(&txn, acme.id, birch.id).await;
    moved.expect("moved");
    let left = months::all_of(&txn, acme.id).await.expect("months");
    assert!(left.is_empty(), "{left:?}");
    let found = months::all_of(&txn, birch.id).await.expect("months");
    let counts: Vec<_> = found
        .iter()
        .map(|row| (row.metered_runs, row.additional_units))
        .collect();
    assert_eq!(counts, [(2, 3), (1, 3)]);
}

#[test]
fn every_old_column_has_its_place() {
    let places = [
        ("monthly_usage.tenant", "usage_months.workspace_id"),
        ("monthly_usage.month", "usage_months.month"),
        ("monthly_usage.metered_runs", "usage_months.metered_runs"),
        (
            "monthly_usage.additional_units",
            "usage_months.additional_units",
        ),
    ];
    let declared = months::declared();
    let new: Vec<_> = declared.iter().flat_map(TableDecl::column_names).collect();
    let wrong = misplaced_columns(&["monthly_usage"], &places, &new);
    assert_eq!(wrong, Vec::<String>::new());
}
