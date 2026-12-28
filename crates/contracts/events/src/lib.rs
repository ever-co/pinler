// SPDX-License-Identifier: Apache-2.0
//! Events: what a module tells the others after it changed something.
//!
//! An event carries ids and states and never a personal record, because it may leave the installation as a webhook. The
//! module that owns it writes a type that implements [`Event`] into its contract crate, so whoever consumes the event
//! depends on that crate and not on the module.

mod personal;

use ever_pinler_core::id::{EventId, WorkspaceId};
use ever_pinler_core::name::EventType;
use ever_pinler_core::record::Cause;
use ever_pinler_core::scope::TenantScope;
use schemars::{JsonSchema, Schema};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use time::OffsetDateTime;
use uuid::Uuid;

pub use personal::personal_data;

/// Who may receive an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// Other modules and plugins of this installation.
    Parts,
    /// The web app of the same workspace, to refresh what it shows.
    WebApp,
    /// Addresses a workspace registered.
    Webhooks,
}

/// The data of one kind of event.
pub trait Event: Serialize + DeserializeOwned + JsonSchema + Send + Sync + 'static {
    /// The type with its version. The part before the first dot is the module that owns it.
    const TYPE: EventType;
    /// When it is sent, in a sentence for the catalogue.
    const DESCRIPTION: &'static str;
    /// Who may receive it.
    const AUDIENCES: &'static [Audience];

    /// The record it is about.
    fn record(&self) -> Option<Uuid>;
}

/// The row of one kind of event in the catalogue.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EventDecl {
    /// The type with its version.
    #[serde(rename = "type")]
    pub event_type: EventType,
    /// When it is sent.
    pub description: String,
    /// Who may receive it.
    pub audiences: Vec<Audience>,
    /// The schema of its data.
    pub schema: Schema,
}

impl EventDecl {
    /// The row of `E`.
    #[must_use]
    pub fn of<E: Event>() -> Self {
        Self {
            event_type: E::TYPE,
            description: E::DESCRIPTION.to_owned(),
            audiences: E::AUDIENCES.to_vec(),
            schema: schemars::schema_for!(E),
        }
    }
}

/// One event as it is stored and delivered. A receiver may get it twice and knows it by its id.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EventEnvelope {
    /// Its id.
    pub id: EventId,
    /// Its type with the version.
    #[serde(rename = "type")]
    pub event_type: EventType,
    /// When the change happened.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub occurred_at: OffsetDateTime,
    /// The workspace it happened in. None for the installation itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<WorkspaceId>,
    /// The record it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record: Option<Uuid>,
    /// The data, as the schema of its type says.
    pub data: Value,
    /// What caused the change, when it was no person: a record, and how many of them stand in a row. Whoever changes
    /// something because of this event passes it on with `txn.caused_by(…)`. An event from before has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cause: Option<Cause>,
}

impl EventEnvelope {
    /// Wraps the data of an event.
    pub fn wrap<E: Event>(
        id: EventId,
        occurred_at: OffsetDateTime,
        workspace: Option<WorkspaceId>,
        event: &E,
    ) -> Result<Self, serde_json::Error> {
        Ok(Self {
            id,
            event_type: E::TYPE,
            occurred_at,
            workspace,
            record: event.record(),
            data: serde_json::to_value(event)?,
            cause: None,
        })
    }

    /// The event as a receiver outside of this installation gets it: without its cause, which says how a workspace works
    /// and helps nobody there.
    #[must_use]
    pub fn for_outside(self) -> Self {
        Self {
            cause: None,
            ..self
        }
    }

    /// The scope of the workspace it happened in.
    #[must_use]
    pub fn scope(&self) -> Option<TenantScope> {
        self.workspace.map(TenantScope::for_workspace)
    }

    /// The data, when it is an event of kind `E`.
    pub fn read<E: Event>(&self) -> Result<Option<E>, serde_json::Error> {
        if self.event_type != E::TYPE {
            return Ok(None);
        }
        E::deserialize(&self.data).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::{ModuleId, RecordKind};
    use ever_pinler_core::record::RecordRef;

    use super::*;

    #[derive(Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct RunFinished {
        run_id: Uuid,
        status: String,
    }

    impl Event for RunFinished {
        const TYPE: EventType = EventType::from_static("example.run.finished.v1");
        const DESCRIPTION: &'static str = "A run came to its end.";
        const AUDIENCES: &'static [Audience] = &[Audience::Parts, Audience::Webhooks];

        fn record(&self) -> Option<Uuid> {
            Some(self.run_id)
        }
    }

    #[test]
    fn an_event_survives_its_envelope() {
        let event = RunFinished {
            run_id: Uuid::from_u128(7),
            status: "done".to_owned(),
        };
        let at = OffsetDateTime::UNIX_EPOCH;
        let wrapped = EventEnvelope::wrap(EventId(Uuid::nil()), at, None, &event).expect("data");
        let json = serde_json::to_value(&wrapped).expect("an envelope");
        assert_eq!(json["type"], "example.run.finished.v1");
        assert_eq!(json["occurred_at"], "1970-01-01T00:00:00Z");
        assert_eq!(json["record"], Uuid::from_u128(7).to_string());
        let back: EventEnvelope = serde_json::from_value(json).expect("the same envelope");
        assert_eq!(back.read::<RunFinished>().expect("readable"), Some(event));
    }

    #[test]
    fn a_cause_stays_in_the_installation_and_an_old_event_has_none() {
        let event = RunFinished {
            run_id: Uuid::from_u128(7),
            status: "done".to_owned(),
        };
        let at = OffsetDateTime::UNIX_EPOCH;
        let plain = EventEnvelope::wrap(EventId(Uuid::nil()), at, None, &event).expect("data");
        let old = serde_json::to_value(&plain).expect("an envelope");
        assert!(old.get("cause").is_none());
        let read: EventEnvelope = serde_json::from_value(old).expect("an old envelope");
        assert_eq!(read, plain);

        let automation = RecordRef::new(
            ModuleId::from_static("automation"),
            RecordKind::from_static("automation"),
            Uuid::from_u128(3),
        );
        let caused = EventEnvelope {
            cause: Some(Cause::by(automation, None)),
            ..plain.clone()
        };
        let json = serde_json::to_value(&caused).expect("an envelope");
        assert_eq!(json["cause"]["depth"], 1);
        let read: EventEnvelope = serde_json::from_value(json).expect("the same envelope");
        assert_eq!(read, caused);
        assert_eq!(caused.for_outside(), plain);
    }

    #[test]
    fn the_catalogue_has_the_schema() {
        let row = EventDecl::of::<RunFinished>();
        let schema = serde_json::to_value(row.schema).expect("a schema");
        assert_eq!(schema["required"], serde_json::json!(["runId", "status"]));
    }
}
