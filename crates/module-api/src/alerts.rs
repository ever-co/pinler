// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert modules declare, and what an event says to the module of alerts.
//!
//! A module that raises alerts declares each kind with the event that sets it off and a function that reads the event:
//! the project, the run it names, when it was observed, or nothing when this event is no occasion for this kind. The
//! module of alerts takes the kinds of the build from the host and never names another module: it knows the kinds only
//! by these declarations.

use std::sync::Arc;

use ever_pinler_core::name::{AlertKind, EventType, ModuleId};
use ever_pinler_events::{Event, EventEnvelope};
use ever_pinler_plugin_api::settings::SettingsSchema;
use schemars::Schema;
use time::OffsetDateTime;
use uuid::Uuid;

/// What an event that raises an alert is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occasion {
    /// The project whose rules are asked.
    pub project: Uuid,
    /// The run the alert names, when a run raised it.
    pub run: Option<Uuid>,
    /// When it was observed. Without one, the time the event was sent.
    pub at: Option<OffsetDateTime>,
    /// The one person it is for. Nobody else sees the alert, and it stays in the inbox.
    pub person: Option<Uuid>,
    /// What the alert says beyond its headline, a line each, as a person reads it in the inbox and by mail. Words of the
    /// build and numbers only: an alert may leave Pinler.
    pub details: Vec<String>,
}

impl Occasion {
    /// An occasion of a project, observed when the event was sent.
    #[must_use]
    pub const fn of_project(project: Uuid) -> Self {
        Self {
            project,
            run: None,
            at: None,
            person: None,
            details: Vec::new(),
        }
    }

    /// An occasion of a project that concerns one person, such as a comment that asks for them.
    #[must_use]
    pub const fn for_person(project: Uuid, person: Uuid) -> Self {
        Self {
            project,
            run: None,
            at: None,
            person: Some(person),
            details: Vec::new(),
        }
    }

    /// The same occasion, which says these lines beyond its headline.
    #[must_use]
    pub fn saying(mut self, details: Vec<String>) -> Self {
        self.details = details;
        self
    }

    /// An occasion a run of a project raised when it ended.
    #[must_use]
    pub const fn of_run(project: Uuid, run: Uuid, ended: OffsetDateTime) -> Self {
        Self {
            project,
            run: Some(run),
            at: Some(ended),
            person: None,
            details: Vec::new(),
        }
    }
}

/// Reads an envelope of the declared event: the occasion, nothing when the event raises another kind, or why the data
/// is no such event.
type Reader = dyn Fn(&EventEnvelope) -> Result<Option<Occasion>, String> + Send + Sync;

/// A kind of alert a module can raise. A rule of a workspace picks it, and the event of that kind sets the alert off.
#[derive(Clone)]
pub struct AlertDecl {
    /// Its name, as saved rules hold it.
    pub kind: AlertKind,
    /// What a person reads in the list of kinds.
    pub title: String,
    /// The event that sets it off.
    pub event: EventType,
    /// The schema of that event.
    pub schema: Schema,
    /// What a person can set for a rule of this kind.
    pub options: SettingsSchema,
    /// Whether it reaches the inbox of a project that has no rule for it. A person may still pause it there.
    pub without_a_rule: bool,
    reader: Arc<Reader>,
}

impl AlertDecl {
    /// An alert the event `E` sets off when `raises` finds an occasion in it. Several kinds may share one event, each
    /// with its own test, such as the kind a finished run names.
    #[must_use]
    pub fn on<E: Event>(
        kind: AlertKind,
        title: impl Into<String>,
        raises: impl Fn(&E) -> Option<Occasion> + Send + Sync + 'static,
    ) -> Self {
        let reader = move |envelope: &EventEnvelope| match envelope.read::<E>() {
            Ok(Some(event)) => Ok(raises(&event)),
            Ok(None) => Err(format!("{} was read as {}", envelope.event_type, E::TYPE)),
            Err(error) => Err(error.to_string()),
        };
        Self {
            kind,
            title: title.into(),
            event: E::TYPE,
            schema: schemars::schema_for!(E),
            options: SettingsSchema::default(),
            without_a_rule: false,
            reader: Arc::new(reader),
        }
    }

    /// With these options.
    #[must_use]
    pub fn options(mut self, options: SettingsSchema) -> Self {
        self.options = options;
        self
    }

    /// For what nobody may learn too late, such as data about to leave: the first event of a project makes the rule for
    /// its inbox, unless there is one already.
    #[must_use]
    pub const fn without_a_rule(mut self) -> Self {
        self.without_a_rule = true;
        self
    }

    /// What this event is to this kind: an occasion, nothing, or why its data is no such event, for the log.
    pub fn occasion(&self, envelope: &EventEnvelope) -> Result<Option<Occasion>, String> {
        (self.reader)(envelope)
    }
}

impl std::fmt::Debug for AlertDecl {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "AlertDecl({} on {})", self.kind, self.event)
    }
}

impl PartialEq for AlertDecl {
    /// Two declarations are equal when they say the same; the function that reads the event is not compared.
    fn eq(&self, other: &Self) -> bool {
        let said = (&self.kind, &self.title, &self.event, &self.schema);
        said == (&other.kind, &other.title, &other.event, &other.schema)
            && self.options == other.options
            && self.without_a_rule == other.without_a_rule
    }
}

/// A kind of alert of the build, with the module that declares it.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclaredKind {
    /// The module.
    pub module: ModuleId,
    /// The kind.
    pub decl: AlertDecl,
}

/// The kinds of alert of a build, in the order of its modules and, within a module, as it declares them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AlertKinds(Vec<DeclaredKind>);

impl AlertKinds {
    /// These kinds, in this order.
    #[must_use]
    pub const fn new(kinds: Vec<DeclaredKind>) -> Self {
        Self(kinds)
    }

    /// Every kind, in order.
    #[must_use]
    pub fn all(&self) -> &[DeclaredKind] {
        &self.0
    }

    /// The kind of this name.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&DeclaredKind> {
        self.0.iter().find(|one| one.decl.kind.as_str() == name)
    }

    /// The names, in order.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(|one| one.decl.kind.as_str()).collect()
    }

    /// Each event that sets off a kind, once, in the order of its first kind.
    #[must_use]
    pub fn events(&self) -> Vec<EventType> {
        let mut events: Vec<EventType> = Vec::new();
        for one in &self.0 {
            if !events.contains(&one.decl.event) {
                events.push(one.decl.event.clone());
            }
        }
        events
    }

    /// The kinds this event sets off, in order.
    pub fn on<'a>(&'a self, event: &'a EventType) -> impl Iterator<Item = &'a DeclaredKind> + 'a {
        self.0.iter().filter(move |one| &one.decl.event == event)
    }

    /// Each kind two modules declare, naming both, for the start to refuse.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for (place, one) in self.0.iter().enumerate() {
            let mut earlier = self.0[..place].iter();
            let first = earlier.find(|it| it.decl.kind == one.decl.kind);
            if let Some(first) = first {
                problems.push(format!(
                    "alert kind {} is declared by both {} and {}",
                    one.decl.kind, first.module, one.module
                ));
            }
        }
        problems
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::id::EventId;
    use ever_pinler_events::Audience;
    use schemars::JsonSchema;
    use serde::{Deserialize, Serialize};
    use serde_json::json;

    use super::*;

    #[derive(Debug, Serialize, Deserialize, JsonSchema)]
    #[serde(rename_all = "camelCase")]
    struct Ended {
        project_id: Uuid,
        run_id: Uuid,
        trigger: Option<String>,
    }

    impl Event for Ended {
        const TYPE: EventType = EventType::from_static("words.run.ended.v1");
        const DESCRIPTION: &'static str = "A run ended.";
        const AUDIENCES: &'static [Audience] = &[Audience::Parts];

        fn record(&self) -> Option<Uuid> {
            Some(self.run_id)
        }
    }

    fn named(kind: &'static str) -> AlertDecl {
        AlertDecl::on::<Ended>(AlertKind::from_static(kind), kind, move |ended| {
            let at = OffsetDateTime::UNIX_EPOCH;
            let raised = ended.trigger.as_deref() == Some(kind);
            raised.then(|| Occasion::of_run(ended.project_id, ended.run_id, at))
        })
    }

    fn envelope(data: serde_json::Value) -> EventEnvelope {
        EventEnvelope {
            id: EventId(Uuid::nil()),
            event_type: Ended::TYPE,
            occurred_at: OffsetDateTime::UNIX_EPOCH,
            workspace: None,
            record: None,
            data,
            cause: None,
        }
    }

    #[test]
    fn a_kind_finds_its_occasion_in_the_event_and_only_its_own() {
        let (project, run) = (Uuid::nil(), Uuid::max());
        let data = json!({ "projectId": project, "runId": run, "trigger": "listing-removed" });
        let ended = envelope(data);
        let expected = Occasion::of_run(project, run, OffsetDateTime::UNIX_EPOCH);
        assert_eq!(
            named("listing-removed").occasion(&ended),
            Ok(Some(expected))
        );
        assert_eq!(named("mention-live").occasion(&ended), Ok(None));
        let broken = envelope(json!({ "projectId": 3 }));
        assert!(named("mention-live").occasion(&broken).is_err());
    }

    #[test]
    fn the_start_names_both_modules_of_a_kind_declared_twice() {
        let of = |module: &'static str, kind: &'static str| DeclaredKind {
            module: ModuleId::from_static(module),
            decl: named(kind),
        };
        let kinds = AlertKinds::new(vec![
            of("submissions", "listing-removed"),
            of("mentions", "mention-live"),
            of("catalog", "listing-removed"),
        ]);
        let expected = "alert kind listing-removed is declared by both submissions and catalog";
        assert_eq!(kinds.problems(), [expected]);
        assert_eq!(kinds.events(), [Ended::TYPE]);
        assert_eq!(kinds.on(&Ended::TYPE).count(), 3);
        let found = kinds.named("mention-live").map(|one| one.module.as_str());
        assert_eq!(found, Some("mentions"));
    }
}
