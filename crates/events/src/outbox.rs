// SPDX-License-Identifier: Apache-2.0
//! Sending events.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::id::{EventId, IdGenerator};
use ever_pinler_core::name::{EventType, ModuleId};
use ever_pinler_db::{DbErr, TenantTxn, Txn};
use ever_pinler_events_api::{Event, EventEnvelope};

use crate::{AskLeaving, LeavingPage};

/// The table of events that wait for their receivers, as the rest of the host sees it.
#[async_trait]
pub trait Outbox: Send + Sync {
    /// Writes an event inside the transaction that changed something.
    async fn write(&self, txn: &Txn, event: EventEnvelope) -> Result<(), DbErr>;

    /// Reads the events with these ids that may leave, of the workspace of the transaction.
    async fn leaving(&self, _: &TenantTxn, _: &[EventId]) -> Result<Vec<EventEnvelope>, DbErr> {
        Err(keeps_none())
    }

    /// Reads on in the list of the events of the workspace that may leave. None: the list never came as far as that place.
    async fn leaving_after(
        &self,
        _: &TenantTxn,
        _: &AskLeaving,
    ) -> Result<Option<LeavingPage>, DbErr> {
        Err(keeps_none())
    }
}

fn keeps_none() -> DbErr {
    DbErr::Custom("this outbox keeps no event to read again".to_owned())
}

struct Parts {
    outbox: Arc<dyn Outbox>,
    module: ModuleId,
    declared: Vec<EventType>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGenerator>,
}

/// The outbox as one module sees it: only with the events it declares. Any other event is refused.
#[derive(Clone)]
pub struct ModuleEvents {
    parts: Arc<Parts>,
    hears: bool,
}

impl ModuleEvents {
    /// The outbox of a module with these events.
    #[must_use]
    pub fn new(
        outbox: Arc<dyn Outbox>,
        module: ModuleId,
        declared: Vec<EventType>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGenerator>,
    ) -> Self {
        let parts = Parts {
            outbox,
            module,
            declared,
            clock,
            ids,
        };
        Self {
            parts: Arc::new(parts),
            hears: false,
        }
    }

    /// The same for a module that listens to every event that may leave. It may also read them again, whoever sent them.
    #[must_use]
    pub fn hearing(self) -> Self {
        Self {
            hears: true,
            ..self
        }
    }

    /// Sends an event when the transaction is kept. It belongs to the workspace of the transaction and has its cause.
    pub async fn emit<E: Event>(&self, txn: &Txn, event: &E) -> Result<EventId, DbErr> {
        let parts = &self.parts;
        if !parts.declared.contains(&E::TYPE) {
            let undeclared = format!("{} declares no event {}", parts.module, E::TYPE);
            return Err(DbErr::Custom(undeclared));
        }
        let id = EventId::new(parts.ids.as_ref());
        let now = parts.clock.now();
        let mut envelope = EventEnvelope::wrap(id, now, txn.workspace(), event)
            .map_err(|error| DbErr::Json(error.to_string()))?;
        envelope.cause = txn.cause().cloned();
        parts.outbox.write(txn, envelope).await?;
        Ok(id)
    }

    /// Reads events again that may leave, by their ids and in that order. One that is older than a month is gone, and one
    /// of another workspace was never there.
    pub async fn leaving(
        &self,
        txn: &TenantTxn,
        ids: &[EventId],
    ) -> Result<Vec<EventEnvelope>, DbErr> {
        self.may_read()?;
        self.parts.outbox.leaving(txn, ids).await
    }

    /// Reads on in the list of the events that may leave. The list never skips one, whatever other transactions do
    /// meanwhile. It gives numbers to the events it shows, so whoever asks keeps the transaction. None: the list never
    /// came as far as that place, as after a backup was put back, and the reader begins again.
    pub async fn leaving_after(
        &self,
        txn: &TenantTxn,
        ask: &AskLeaving,
    ) -> Result<Option<LeavingPage>, DbErr> {
        self.may_read()?;
        self.parts.outbox.leaving_after(txn, ask).await
    }

    fn may_read(&self) -> Result<(), DbErr> {
        if self.hears {
            return Ok(());
        }
        let module = &self.parts.module;
        let log = format!("{module} does not listen to the events that leave");
        Err(DbErr::Custom(log))
    }
}

impl std::fmt::Debug for ModuleEvents {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ModuleEvents({})", self.parts.module)
    }
}
