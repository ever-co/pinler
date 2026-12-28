// SPDX-License-Identifier: Apache-2.0
//! The table of events, and their way to whoever takes them.
//!
//! An event is written in the transaction of the change, together with one job for each consumer that takes it. From
//! there on a delivery is a job like any other: one server has it, it is tried again on the same schedule, and the row of
//! one that failed for good stays with its reason. What one consumer does with an event changes nothing for the others.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::{EventId, WorkspaceId};
use ever_pinler_core::name::{EventType, JobKind, ModuleId, NameError, TableName, TaskName};
use ever_pinler_db::{
    Db, DbErr, MigrationSet, NoPolicy, TableDecl, TenantTxn, Txn, reference_to_workspace,
};
use ever_pinler_events_api::{Audience, EventDecl, EventEnvelope};
use ever_pinler_jobs::{
    IntervalTask, Job, JobDecl, JobError, JobHandler, JobQueue, NewJob, TaskHandler,
};
use sea_orm::ActiveValue;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Index, Table};
use sea_orm_migration::schema::{
    json_binary, json_binary_null, pk_uuid, text, timestamp_with_time_zone, uuid_null,
};
use sea_orm_migration::{MigrationName, MigrationTrait, SchemaManager};
use time::OffsetDateTime;

use crate::{AskLeaving, ConsumerDecl, EventHandler, LeavingPage, ListenerDecl, Outbox, Question};
use crate::{audit_table, leaving};

/// An event is kept for so long. Its last delivery is long over by then.
const KEPT: Duration = Duration::from_hours(24 * 30);

#[sea_orm::model]
#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
#[sea_orm(table_name = "host_events")]
pub(crate) struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub(crate) id: Uuid,
    pub(crate) event_type: String,
    pub(crate) workspace_id: Option<Uuid>,
    pub(crate) record: Option<Uuid>,
    pub(crate) occurred_at: OffsetDateTime,
    pub(crate) data: Json,
    pub(crate) cause: Option<Json>,
    /// Its number in the list of the events that may leave. None: it never leaves. Zero: nobody asked for it yet.
    pub(crate) place: Option<i64>,
}

impl ActiveModelBehavior for ActiveModel {}

impl TryFrom<Model> for EventEnvelope {
    type Error = JobError;

    /// A row that cannot be read stays as it is, so asking again helps nobody.
    fn try_from(row: Model) -> Result<Self, JobError> {
        let event_type = EventType::parse(row.event_type);
        let cause = row.cause.map(serde_json::from_value).transpose();
        Ok(Self {
            id: EventId(row.id),
            event_type: event_type.map_err(|error| JobError::Permanent(error.to_string()))?,
            occurred_at: row.occurred_at,
            workspace: row.workspace_id.map(WorkspaceId),
            record: row.record,
            data: row.data,
            cause: cause.map_err(|error| JobError::Permanent(error.to_string()))?,
        })
    }
}

/// The kind of the job that takes an event to this consumer.
fn delivery_to(consumer: &TaskName) -> Result<JobKind, NameError> {
    JobKind::parse(format!("event-{consumer}"))
}

/// The table of events. It knows every consumer, because an event is addressed when it is written.
pub struct EventTable {
    queue: Arc<dyn JobQueue>,
    receivers: BTreeMap<EventType, Vec<(ModuleId, JobKind)>>,
    audiences: BTreeMap<EventType, Vec<Audience>>,
    listeners: Vec<Listener>,
}

/// Who listens to every event for an audience.
struct Listener {
    module: ModuleId,
    delivery: JobKind,
    audience: Audience,
    question: Arc<dyn Question>,
}

impl EventTable {
    /// Without a consumer yet.
    #[must_use]
    pub fn new(queue: Arc<dyn JobQueue>) -> Self {
        Self {
            queue,
            receivers: BTreeMap::new(),
            audiences: BTreeMap::new(),
            listeners: Vec::new(),
        }
    }

    /// With the events a module declares. Of an event nobody declared here, the table does not know that it may leave.
    #[must_use]
    pub fn with_events(mut self, events: Vec<EventDecl>) -> Self {
        let audiences = events
            .into_iter()
            .map(|event| (event.event_type, event.audiences));
        self.audiences.extend(audiences);
        self
    }

    /// With the listeners of a module.
    pub fn with_listeners<C>(
        mut self,
        module: &ModuleId,
        listeners: &[ListenerDecl<C>],
    ) -> Result<Self, NameError> {
        for listener in listeners {
            self.listeners.push(Listener {
                module: module.clone(),
                delivery: delivery_to(&listener.name)?,
                audience: listener.audience,
                question: Arc::clone(&listener.question),
            });
        }
        Ok(self)
    }

    /// Whether an event names an audience. One of the installation itself has none outside of it.
    fn is_for(&self, event: &EventEnvelope, audience: Audience) -> bool {
        let audiences = self.audiences.get(&event.event_type);
        event.workspace.is_some() && audiences.is_some_and(|all| all.contains(&audience))
    }

    /// Who listens to this event and wants it in its workspace.
    async fn heard_by(&self, txn: &Txn, event: &EventEnvelope) -> Result<Vec<&Listener>, DbErr> {
        let mut heard_by = Vec::new();
        let Some(workspace) = event.workspace else {
            return Ok(heard_by);
        };
        for listener in &self.listeners {
            let is_for = self.is_for(event, listener.audience);
            if is_for && listener.question.wants(txn, workspace, event).await? {
                heard_by.push(listener);
            }
        }
        Ok(heard_by)
    }

    /// With the consumers of a module.
    pub fn with<C>(
        mut self,
        module: &ModuleId,
        consumers: &[ConsumerDecl<C>],
    ) -> Result<Self, NameError> {
        for consumer in consumers {
            let receiver = (module.clone(), delivery_to(&consumer.name)?);
            let receivers = self.receivers.entry(consumer.event.clone());
            receivers.or_default().push(receiver);
        }
        Ok(self)
    }
}

impl std::fmt::Debug for EventTable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_map().entries(&self.receivers).finish()
    }
}

#[async_trait]
impl Outbox for EventTable {
    async fn write(&self, txn: &Txn, event: EventEnvelope) -> Result<(), DbErr> {
        let id = event.id.uuid();
        let receivers = self.receivers.get(&event.event_type);
        let heard_by = self.heard_by(txn, &event).await?;
        let place = self.is_for(&event, Audience::Webhooks);
        let cause = event.cause.map(serde_json::to_value).transpose();
        let cause = cause.map_err(|error| DbErr::Json(error.to_string()))?;
        let row = ActiveModel {
            id: ActiveValue::Set(id),
            event_type: ActiveValue::Set(event.event_type.to_string()),
            workspace_id: ActiveValue::Set(event.workspace.map(WorkspaceId::uuid)),
            record: ActiveValue::Set(event.record),
            occurred_at: ActiveValue::Set(event.occurred_at),
            data: ActiveValue::Set(event.data),
            cause: ActiveValue::Set(cause),
            place: ActiveValue::Set(place.then_some(leaving::WAITING)),
        };
        Entity::insert(row)
            .exec_without_returning(txn.conn())
            .await?;
        let receivers = receivers.into_iter().flatten();
        let receivers = receivers.map(|(module, delivery)| (module, delivery));
        let listeners = heard_by.iter().map(|one| (&one.module, &one.delivery));
        for (module, delivery) in receivers.chain(listeners) {
            let delivery = NewJob::about(delivery.clone(), id).key(id.to_string());
            self.queue.add(txn, module, delivery).await?;
        }
        Ok(())
    }

    async fn leaving(&self, txn: &TenantTxn, ids: &[EventId]) -> Result<Vec<EventEnvelope>, DbErr> {
        leaving::by_ids(txn, ids).await
    }

    async fn leaving_after(
        &self,
        txn: &TenantTxn,
        ask: &AskLeaving,
    ) -> Result<Option<LeavingPage>, DbErr> {
        leaving::page(txn, ask).await
    }
}

/// Takes one event to one consumer.
struct Delivery<C> {
    db: Db,
    handler: Arc<dyn EventHandler<C>>,
}

#[async_trait]
impl<C: Send + Sync> JobHandler<C> for Delivery<C> {
    async fn run(&self, cx: &C, job: &Job) -> Result<(), JobError> {
        let gone = || JobError::Permanent("the event is not there any more".to_owned());
        let id = job.record.ok_or_else(gone)?;
        let txn = self.db.plain_txn().await?;
        let row = Entity::find_by_id(id).one(txn.conn()).await?;
        txn.commit().await?;
        let envelope = EventEnvelope::try_from(row.ok_or_else(gone)?)?;
        self.handler.handle(cx, &envelope).await
    }
}

/// The jobs that take events to the consumers of a module. A module that is off for a workspace does not get the events
/// of that time later either.
pub fn deliveries<C: Send + Sync + 'static>(
    db: &Db,
    consumers: Vec<ConsumerDecl<C>>,
) -> Result<Vec<JobDecl<C>>, NameError> {
    let consumers = consumers.into_iter();
    let deliveries = consumers.map(|consumer| delivery(db, &consumer.name, consumer.handler));
    deliveries.collect()
}

/// The jobs that take events to the listeners of a module, by the same rules.
pub fn hearings<C: Send + Sync + 'static>(
    db: &Db,
    listeners: Vec<ListenerDecl<C>>,
) -> Result<Vec<JobDecl<C>>, NameError> {
    let listeners = listeners.into_iter();
    let hearings = listeners.map(|listener| delivery(db, &listener.name, listener.handler));
    hearings.collect()
}

fn delivery<C: Send + Sync + 'static>(
    db: &Db,
    name: &TaskName,
    handler: Arc<dyn EventHandler<C>>,
) -> Result<JobDecl<C>, NameError> {
    let delivery = Delivery {
        db: db.clone(),
        handler,
    };
    let declared = JobDecl::new(delivery_to(name)?, delivery);
    Ok(declared.skipped_while_off().also_on_a_demo())
}

/// Removes events that are older than a month. The host runs it once a day.
#[must_use]
pub fn forget_events(db: Db, clock: Arc<dyn Clock>) -> IntervalTask<()> {
    let name = TaskName::from_static("forget-events");
    IntervalTask::new(name, Duration::from_hours(24), Forget { db, clock })
}

struct Forget {
    db: Db,
    clock: Arc<dyn Clock>,
}

#[async_trait]
impl TaskHandler<()> for Forget {
    async fn run(&self, (): &()) -> Result<(), JobError> {
        let txn = self.db.plain_txn().await?;
        Entity::delete_many()
            .filter(Column::OccurredAt.lt(self.clock.now() - KEPT))
            .exec(txn.conn())
            .await?;
        txn.commit().await?;
        Ok(())
    }
}

/// The tables of this crate, for the migrator.
#[must_use]
pub fn migration_set() -> MigrationSet {
    let events = "A server delivers the events of every workspace. A row holds ids and states.";
    let entries = "What was changed in the installation and belongs to no workspace.";
    let listed = |name: &'static str, reason: &str| {
        TableDecl::listed(TableName::from_static(name), NoPolicy::Installation, reason)
    };
    let tables = vec![
        listed("host_events", events).entity(Entity),
        TableDecl::workspace(TableName::from_static("host_audit"))
            .entity(audit_table::of_workspace::Entity),
        listed("host_installation_audit", entries).entity(audit_table::of_installation::Entity),
        leaving::table(),
    ];
    let migrations: fn() -> Vec<Box<dyn MigrationTrait>> = || {
        vec![
            Box::new(CreateEvents),
            Box::new(audit_table::CreateAudit),
            Box::new(AddCause),
            Box::new(leaving::AddPlace),
        ]
    };
    MigrationSet::of_host("events", migrations, tables)
}

struct CreateEvents;

impl MigrationName for CreateEvents {
    fn name(&self) -> &'static str {
        "m0001_events"
    }
}

#[async_trait]
impl MigrationTrait for CreateEvents {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let mut of_workspace = reference_to_workspace("host_events");
        let events = Table::create()
            .table(Entity)
            .col(pk_uuid(Column::Id))
            .col(text(Column::EventType))
            .col(uuid_null(Column::WorkspaceId))
            .col(uuid_null(Column::Record))
            .col(timestamp_with_time_zone(Column::OccurredAt))
            .col(json_binary(Column::Data))
            .foreign_key(&mut of_workspace)
            .to_owned();
        manager.create_table(events).await?;
        let by_workspace = Index::create()
            .name("host_events_by_workspace")
            .table(Entity)
            .col(Column::WorkspaceId)
            .col(Column::Id)
            .to_owned();
        manager.create_index(by_workspace).await?;
        let by_time = Index::create()
            .name("host_events_by_time")
            .table(Entity)
            .col(Column::OccurredAt)
            .to_owned();
        manager.create_index(by_time).await
    }
}

struct AddCause;

impl MigrationName for AddCause {
    fn name(&self) -> &'static str {
        "m0003_event_cause"
    }
}

#[async_trait]
impl MigrationTrait for AddCause {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        let events = Table::alter()
            .table(Entity)
            .add_column(json_binary_null(Column::Cause))
            .to_owned();
        manager.alter_table(events).await
    }
}
