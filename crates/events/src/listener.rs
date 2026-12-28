// SPDX-License-Identifier: Apache-2.0
//! Listening to every event for an audience, whatever its type is.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::TaskName;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_events_api::{Audience, EventEnvelope};

use crate::EventHandler;

/// Asks whether somebody in a workspace wants an event at all, so that an event nobody waits for costs no job.
///
/// It is asked inside the transaction that sends the event, by any module. So it reads as little as it can, one row over
/// an index, and never writes. When it fails, the change is undone with the event.
#[async_trait]
pub trait Question: Send + Sync {
    /// Whether the listener should get this event.
    async fn wants(
        &self,
        txn: &Txn,
        workspace: WorkspaceId,
        event: &EventEnvelope,
    ) -> Result<bool, DbErr>;
}

/// A listener a module registers for every event that names an audience, also for those of modules that come later.
///
/// An event of the installation itself belongs to no workspace and never comes here.
pub struct ListenerDecl<C> {
    /// Its name, unique among the consumers and listeners of the module.
    pub name: TaskName,
    /// The audience.
    pub audience: Audience,
    /// Asked before a job is queued.
    pub question: Arc<dyn Question>,
    /// Takes the event, in a job of its own. It may get the same event twice and knows it by the id of the envelope.
    pub handler: Arc<dyn EventHandler<C>>,
}

impl<C: Sync + 'static> ListenerDecl<C> {
    /// A listener for an audience.
    #[must_use]
    pub fn new(
        name: TaskName,
        audience: Audience,
        question: impl Question + 'static,
        handler: impl EventHandler<C> + 'static,
    ) -> Self {
        Self {
            name,
            audience,
            question: Arc::new(question),
            handler: Arc::new(handler),
        }
    }
}

impl<C> std::fmt::Debug for ListenerDecl<C> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "ListenerDecl({} of {:?})",
            self.name, self.audience
        )
    }
}
