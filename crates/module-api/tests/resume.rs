// SPDX-License-Identifier: Apache-2.0
//! A module with a job that goes on by itself queues it again when a workspace switches the module on, and at no other
//! time.

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{JobKind, ModuleId};
use ever_pinler_db::TenantTxn;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_events::ConsumerDecl;
use ever_pinler_jobs::{Job, JobDecl, JobError, JobHandler, NewJob};
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_module_api::{Module, ModuleContext, Resume, resumed};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_test_utils::two_workspaces;

const GARDENS: ModuleId = ModuleId::from_static("gardens");
const WORDS: ModuleId = ModuleId::from_static("words");
const WATER: JobKind = JobKind::from_static("water");

/// Waters every day, and forgets it when nobody tells it again.
struct GardensModule;

struct Water;

#[async_trait]
impl JobHandler<ModuleContext> for Water {
    async fn run(&self, _: &ModuleContext, _: &Job) -> Result<(), JobError> {
        Ok(())
    }
}

struct WaterAgain;

#[async_trait]
impl Resume for WaterAgain {
    async fn resume(&self, cx: &ModuleContext, txn: &TenantTxn) -> Result<(), JobError> {
        let garden = txn.scope().workspace().uuid();
        let job = NewJob::about(WATER, garden).key(garden.to_string());
        cx.jobs().add(txn, job).await?;
        Ok(())
    }
}

impl Module for GardensModule {
    fn id(&self) -> ModuleId {
        GARDENS
    }

    fn manifest(&self) -> Manifest {
        let summary = "Waters every day.";
        Manifest::module(GARDENS, "Gardens", summary, Version::new(0, 1, 0))
    }

    fn jobs(&self) -> Vec<JobDecl<ModuleContext>> {
        vec![JobDecl::new(WATER, Water)]
    }

    fn consumers(&self) -> Vec<ConsumerDecl<ModuleContext>> {
        vec![resumed(GARDENS, WaterAgain)]
    }
}

#[tokio::test]
async fn a_job_that_goes_on_by_itself_begins_again_when_its_module_is_switched_on() {
    let database = TestDatabase::migrated([]).await;
    let host = TestHost::new(database.app().await);
    let [acme, birch] = two_workspaces();
    host.switched(&GardensModule, &acme, &GARDENS, false).await;
    host.switched(&GardensModule, &acme, &WORDS, true).await;
    assert_eq!(host.jobs().len(), 0, "it is off, and another one is on");

    host.switched(&GardensModule, &acme, &GARDENS, true).await;
    host.switched(&GardensModule, &acme, &GARDENS, true).await;
    let jobs = host.jobs();
    let queued: Vec<_> = jobs.iter().map(|job| (&job.kind, job.record)).collect();
    assert_eq!(queued, [(&WATER, Some(acme.id.uuid()))]);

    host.switched(&GardensModule, &birch, &GARDENS, true).await;
    assert_eq!(host.jobs()[1].record, Some(birch.id.uuid()));
}
