// SPDX-License-Identifier: Apache-2.0
//! A call that costs money is sent once, also when nobody hears how it ended.

use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::JobId;
use ever_pinler_core::name::JobKind;
use ever_pinler_core::principal::WorkspaceKind;
use ever_pinler_jobs::{Job, JobDecl, JobEnd, JobError, JobHandler};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::outbound::{HttpRequest, Reason};
use ever_pinler_plugin_api::{Capability, HostRule};
use ever_pinler_plugin_host::Registry;
use time::OffsetDateTime;
use url::Url;
use uuid::Uuid;

use crate::support::*;

contract! {
    /// Looks things up, for money or for nothing.
    trait LookUp = "example.look-up" @ 1, Connection {
        /// Costs money.
        fn paid(Nothing) -> Nothing as "paid", resend Never;
        /// Costs nothing.
        fn free(Nothing) -> Nothing as "free", resend Safe;
    }
}

/// Passes every error on with `?` and thinks of nothing else.
struct Careless(HostHandle);

impl Careless {
    async fn ask(&self) -> Answer<Nothing> {
        let url = Url::parse("https://api.example.com/").expect("an address");
        self.0.http()?.send(HttpRequest::get(url)).await?;
        Ok(Nothing {})
    }
}

#[async_trait]
impl LookUp for Careless {
    async fn paid(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        self.ask().await
    }

    async fn free(&self, _: &Call, _: Nothing) -> Answer<Nothing> {
        self.ask().await
    }
}

/// Looks one thing up in the background.
struct Work {
    is_paid: bool,
    ends: Arc<Mutex<Vec<JobEnd>>>,
}

#[async_trait]
impl JobHandler<ModuleContext> for Work {
    async fn run(&self, cx: &ModuleContext, job: &Job) -> Result<(), JobError> {
        let part = part_id("example.careless");
        let supplier = cx.connected::<dyn LookUp>(&job.scope()?, &part).await;
        let supplier = supplier.map_err(JobError::retry)?;
        if self.is_paid {
            supplier.paid(&call(), Nothing {}).await?;
        } else {
            supplier.free(&call(), Nothing {}).await?;
        }
        Ok(())
    }

    async fn ended(&self, _: &ModuleContext, _: &Job, end: &JobEnd) -> Result<(), JobError> {
        self.ends.lock().expect("the list").push(end.clone());
        Ok(())
    }
}

/// Runs a job to its end, as the worker does, without the time between the attempts.
async fn run_to_its_end(decl: &JobDecl<ModuleContext>, cx: &ModuleContext, mut job: Job) -> Job {
    loop {
        let Err(error) = decl.handler.run(cx, &job).await else {
            return job;
        };
        let goes_on =
            matches!(error, JobError::Retry { .. }) && decl.retry.wait_after(job.attempt).is_some();
        if goes_on {
            job.attempt += 1;
            continue;
        }
        let log = error.to_string();
        let end = JobEnd::Failed { log };
        let ended = decl.handler.ended(cx, &job, &end).await;
        ended.expect("the module takes it");
        return job;
    }
}

#[tokio::test]
async fn a_paid_call_is_never_sent_twice_when_its_answer_was_lost() {
    let hosts = vec![HostRule::Named("api.example.com".into())];
    let manifest = plugin("example.careless")
        .provides::<dyn LookUp>()
        .capability(Capability::Http(hosts));
    let careless = || TestPlugin {
        manifest: manifest.clone(),
        register: |registrar| registrar.provide::<dyn LookUp>(|host| Ok(Arc::new(Careless(host)))),
    };
    let registry = || {
        Registry::default()
            .module(module("research"))
            .plugin(careless())
    };
    for (reason, is_paid, calls, end) in [
        (Reason::TimedOut, true, 1, "outcome_unknown: no answer"),
        (
            Reason::ConnectionClosed,
            true,
            1,
            "outcome_unknown: no answer",
        ),
        (Reason::ConnectionRefused, true, 6, "not_reached: no answer"),
        (Reason::TimedOut, false, 6, "answer_lost: no answer"),
    ] {
        let outside = Unreachable(Mutex::default(), reason, Mutex::default());
        let running = start_with(&registry(), &[], outside).expect("a host");
        let scope = running.records.add(WorkspaceKind::Team);
        let ends = Arc::default();
        let work = Work {
            is_paid,
            ends: Arc::clone(&ends),
        };
        let kind = JobKind::from_static("look-up");
        let decl = JobDecl::new(kind.clone(), work);
        let job = Job {
            id: JobId(Uuid::nil()),
            kind,
            workspace: Some(scope.workspace()),
            record: None,
            attempt: 1,
            queued_at: OffsetDateTime::UNIX_EPOCH,
        };
        let job = run_to_its_end(&decl, running.context("research"), job).await;
        let sent = running.calls.0.lock().expect("the calls").len();
        let label = format!("{reason:?}, paid: {is_paid}");
        assert_eq!(sent, calls, "{label}");
        assert_eq!(job.attempt as usize, calls, "{label}");
        let log = end.to_owned();
        let ends = ends.lock().expect("the list").clone();
        assert_eq!(ends, [JobEnd::Failed { log }], "{label}");
    }
}
