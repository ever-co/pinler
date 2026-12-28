// SPDX-License-Identifier: Apache-2.0
//! What the role `worker` does: the jobs and tasks of every module, the delivery of events, and the tasks of the host.

use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::{Connections, OwnerDb};
use ever_pinler_events::{EventTable, deliveries, forget_events, hearings};
use ever_pinler_http::forget_request_keys;
use ever_pinler_jobs::{
    HOST, IntervalTask, JobError, JobTable, TaskHandler, Worker, WorkerSettings,
};
use ever_pinler_life_cycle::{LifeCycle, erases_task, orders_task};
use ever_pinler_plugin_host::{Host, Installation};
use ever_pinler_worker::{Background, CancellationToken};

use crate::running::StartError;

const DAY: Duration = Duration::from_hours(24);

/// A request that is sent again later than this counts as a new one.
const KEYS_KEPT: Duration = Duration::from_hours(24 * 30);

/// The table of events, with every consumer and listener of the installation as a receiver.
pub(crate) fn events(
    installation: &Installation,
    queue: &JobTable,
) -> Result<EventTable, StartError> {
    let mut table = EventTable::new(Arc::new(queue.clone()));
    for module in installation.modules() {
        let consumers = module.module.consumers();
        let listeners = module.module.listeners();
        let with_module = table
            .with_events(module.module.events())
            .with(&module.id, &consumers)
            .and_then(|table| table.with_listeners(&module.id, &listeners));
        table = with_module.map_err(|error| refused(&module.id, &error))?;
    }
    Ok(table)
}

/// Whose work there is, and what the work of the host needs.
pub(crate) struct Work<'a> {
    pub(crate) host: &'a Arc<Host>,
    pub(crate) connections: &'a Connections,
    pub(crate) clock: &'a Arc<dyn Clock>,
    pub(crate) life: &'a Arc<LifeCycle>,
    /// Whether this is the public demo. It leaves the jobs that may ask another service in their queue.
    pub(crate) is_demo: bool,
}

/// The worker with the work of every module that runs.
pub(crate) fn jobs(
    work: &Work<'_>,
    queue: JobTable,
    settings: WorkerSettings,
) -> Result<Jobs, StartError> {
    let Work {
        host,
        connections,
        clock,
        life,
        is_demo,
    } = *work;
    let db = &connections.app;
    let keys = ForgetRequestKeys {
        db: connections.owner.clone(),
        clock: Arc::clone(clock),
    };
    let of_host = vec![
        forget_events(db.clone(), Arc::clone(clock)),
        IntervalTask::new(TaskName::from_static("forget-request-keys"), DAY, keys),
        orders_task(Arc::clone(life)),
        erases_task(Arc::clone(life)),
    ];
    let switches = Arc::clone(host);
    let mut worker = Worker::new(queue, switches, settings).with(&HOST, &(), Vec::new(), of_host);
    for module in host.installation().modules() {
        let Some(context) = host.context(&module.id) else {
            continue;
        };
        let mut jobs = module.module.jobs();
        let consumers = deliveries(db, module.module.consumers());
        jobs.extend(consumers.map_err(|error| refused(&module.id, &error))?);
        let listeners = hearings(db, module.module.listeners());
        jobs.extend(listeners.map_err(|error| refused(&module.id, &error))?);
        jobs.retain(|job| job.runs_on_demo || !is_demo);
        worker = worker.with(&module.id, context, jobs, module.module.tasks());
    }
    if !worker.problems().is_empty() {
        return Err(StartError::Parts(worker.problems().join("\n")));
    }
    Ok(Jobs(Arc::new(worker)))
}

fn refused(module: &impl std::fmt::Display, error: &impl std::fmt::Display) -> StartError {
    StartError::Parts(format!("{module}: {error}"))
}

/// The worker as a part of the server.
#[derive(Clone)]
pub(crate) struct Jobs(pub Arc<Worker>);

#[async_trait]
impl Background for Jobs {
    fn name(&self) -> &'static str {
        "jobs"
    }

    async fn run(&self, stop: CancellationToken) -> Result<(), String> {
        Arc::clone(&self.0).run(stop.cancelled_owned()).await;
        Ok(())
    }
}

/// Removes the keys of old requests, for every workspace at once. Only the owner of the tables sees them all.
struct ForgetRequestKeys {
    db: OwnerDb,
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl TaskHandler<()> for ForgetRequestKeys {
    async fn run(&self, (): &()) -> Result<(), JobError> {
        let txn = self.db.txn().await?;
        forget_request_keys(&txn, self.clock.now() - KEYS_KEPT).await?;
        txn.commit().await?;
        Ok(())
    }
}
