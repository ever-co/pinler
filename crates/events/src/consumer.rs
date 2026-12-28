// SPDX-License-Identifier: Apache-2.0
//! Receiving events.

use std::marker::PhantomData;
use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::{EventType, TaskName};
use ever_pinler_events_api::{Event, EventEnvelope};
use ever_pinler_jobs::JobError;

/// Reacts to one kind of event. It may get the same event twice and knows it by the id of the envelope.
#[async_trait]
pub trait EventConsumer<C: Sync, E: Event>: Send + Sync {
    /// Takes one event.
    async fn consume(&self, cx: &C, event: E, envelope: &EventEnvelope) -> Result<(), JobError>;
}

/// A consumer whose kind of event is not part of its type, so the host can hold all of them.
#[async_trait]
pub trait EventHandler<C: Sync>: Send + Sync {
    /// Takes one event.
    async fn handle(&self, cx: &C, envelope: &EventEnvelope) -> Result<(), JobError>;
}

struct Typed<T, E> {
    consumer: T,
    event: PhantomData<fn() -> E>,
}

#[async_trait]
impl<C, E, T> EventHandler<C> for Typed<T, E>
where
    C: Sync,
    E: Event,
    T: EventConsumer<C, E>,
{
    async fn handle(&self, cx: &C, envelope: &EventEnvelope) -> Result<(), JobError> {
        let event = envelope
            .read::<E>()
            .map_err(|error| JobError::Permanent(error.to_string()))?;
        let Some(event) = event else {
            let log = format!("{} was delivered as {}", envelope.event_type, E::TYPE);
            return Err(JobError::Permanent(log));
        };
        self.consumer.consume(cx, event, envelope).await
    }
}

/// A consumer a module registers.
pub struct ConsumerDecl<C> {
    /// Its name, unique within the module. Each consumer gets every event once, whatever the others do with it.
    pub name: TaskName,
    /// The event it takes.
    pub event: EventType,
    /// Takes it.
    pub handler: Arc<dyn EventHandler<C>>,
}

impl<C: Sync + 'static> ConsumerDecl<C> {
    /// A consumer of the event `E`.
    #[must_use]
    pub fn of<E: Event>(name: TaskName, consumer: impl EventConsumer<C, E> + 'static) -> Self {
        Self {
            name,
            event: E::TYPE,
            handler: Arc::new(Typed {
                consumer,
                event: PhantomData::<fn() -> E>,
            }),
        }
    }
}

impl<C> std::fmt::Debug for ConsumerDecl<C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "ConsumerDecl({} of {})", self.name, self.event)
    }
}
