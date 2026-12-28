// SPDX-License-Identifier: Apache-2.0
//! No workspace sees or changes the checks of another.

use ever_pinler_core::id::{IdGenerator as _, SystemIds};
use ever_pinler_db::testing::{Probe, TestDatabase};
use ever_pinler_module_api::Module as _;
use ever_pinler_test_utils::TEST_NOW;

use super::*;
use crate::PlatformModule;

const PLUGIN: PartId = PartId::from_static("example.search");

#[tokio::test]
async fn no_workspace_sees_or_changes_the_checks_of_another() {
    let database = TestDatabase::migrated(PlatformModule.migrations()).await;
    let add = async |txn: &TenantTxn| begin(txn, &PLUGIN, SystemIds.next(), TEST_NOW).await;
    let probe = Probe::start(&database, add).await.expect("no leak");
    let theirs = probe.ids_of_the_other(&TABLE).await;
    let theirs = theirs.expect("the check of the other one")[0];

    probe.read("the checks", all).await.expect("no leak");
    let asks = async |txn: &TenantTxn| waiting(txn, theirs).await;
    probe.read("a waiting check", asks).await.expect("no leak");
    let failed = || Finding::Failed("no".to_owned());
    for (what, finding) in [("fail", failed()), ("drop", Finding::Nothing)] {
        let end = async |txn: &TenantTxn| finish(txn, theirs, finding.clone(), TEST_NOW).await;
        probe.write(what, end).await.expect("no leak");
    }
    let begins = async |txn: &TenantTxn| begin(txn, &PLUGIN, SystemIds.next(), TEST_NOW).await;
    probe.write("begin a check", begins).await.expect("no leak");
    let forgets = async |txn: &TenantTxn| forget(txn, &PLUGIN).await;
    probe.write("forget", forgets).await.expect("no leak");
}
