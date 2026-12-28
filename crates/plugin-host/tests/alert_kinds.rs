// SPDX-License-Identifier: Apache-2.0
//! The kinds of alert of a build come from the modules that raise them, and two modules that declare one kind keep the
//! server from starting. The three modules here stand in for research, submissions and mentions, which declare the
//! eight kinds of the old product.

use ever_pinler_core::name::{AlertKind, EventType, ModuleId};
use ever_pinler_events::{Audience, Event};
use ever_pinler_module_api::{AlertDecl, Module, Occasion};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_host::Registry;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

const VERSION: Version = Version::new(0, 1, 0);

/// The event of a finished run, as the contract of research holds it.
#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
struct RunFinished {
    run_id: Uuid,
    project_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String")]
    completed_at: OffsetDateTime,
    trigger: Option<String>,
}

impl Event for RunFinished {
    const TYPE: EventType = EventType::from_static("research.run.finished.v1");
    const DESCRIPTION: &'static str = "A research run came to its end.";
    const AUDIENCES: &'static [Audience] = &[Audience::Parts];

    fn record(&self) -> Option<Uuid> {
        Some(self.run_id)
    }
}

/// A kind the run that ended names.
fn named(kind: &'static str, title: &'static str) -> AlertDecl {
    AlertDecl::on::<RunFinished>(AlertKind::from_static(kind), title, move |run| {
        let raised = run.trigger.as_deref() == Some(kind);
        raised.then(|| Occasion::of_run(run.project_id, run.run_id, run.completed_at))
    })
}

/// A module that only declares kinds of alert.
struct Raises(&'static str, Vec<(&'static str, &'static str)>);

impl Module for Raises {
    fn id(&self) -> ModuleId {
        ModuleId::from_static(self.0)
    }

    fn manifest(&self) -> Manifest {
        Manifest::module(self.id(), self.0, "Raises alerts.", VERSION)
    }

    fn alerts(&self) -> Vec<AlertDecl> {
        let kinds = self.1.iter();
        kinds.map(|(kind, title)| named(kind, title)).collect()
    }
}

fn research() -> Raises {
    let kinds = vec![
        ("run-failed", "Failed check"),
        ("rank-changed", "Organic rank change"),
    ];
    Raises("research", kinds)
}

fn submissions() -> Raises {
    let kinds = vec![
        ("listing-removed", "Listing removed"),
        ("submissions-weekly", "Weekly submissions summary"),
    ];
    Raises("submissions", kinds)
}

fn mentions() -> Raises {
    let kinds = vec![
        ("outreach-needs-you", "Reply needs you"),
        ("pitch-drafted", "Draft ready"),
        ("mention-live", "Mention live"),
        ("mention-removed", "Mention removed"),
    ];
    Raises("mentions", kinds)
}

#[test]
fn the_three_modules_declare_the_eight_kinds_of_the_old_product() {
    let registry = Registry::default()
        .module(research())
        .module(submissions())
        .module(mentions());
    assert_eq!(registry.problems(&VERSION), Vec::<String>::new());
    let kinds = registry.alert_kinds();
    let by_module = [
        "run-failed",
        "rank-changed",
        "listing-removed",
        "submissions-weekly",
        "outreach-needs-you",
        "pitch-drafted",
        "mention-live",
        "mention-removed",
    ];
    assert_eq!(kinds.names(), by_module, "in the order of the modules");
    let mut sorted = kinds.names();
    sorted.sort_unstable();
    let mut old = [
        "run-failed",
        "rank-changed",
        "listing-removed",
        "outreach-needs-you",
        "pitch-drafted",
        "mention-live",
        "mention-removed",
        "submissions-weekly",
    ];
    old.sort_unstable();
    assert_eq!(sorted, old, "the eight of the old product");
    assert_eq!(
        kinds.events(),
        [RunFinished::TYPE],
        "one event for all eight"
    );
    let weekly = kinds
        .named("submissions-weekly")
        .map(|one| one.module.as_str());
    assert_eq!(weekly, Some("submissions"));
}

#[test]
fn two_modules_that_declare_one_kind_keep_the_server_from_starting() {
    let registry = Registry::default()
        .module(submissions())
        .module(Raises("catalog", vec![("listing-removed", "Listing gone")]));
    let expected = "alert kind listing-removed is declared by both submissions and catalog";
    assert_eq!(registry.problems(&VERSION), [expected]);
}

#[test]
fn a_kind_reads_only_the_runs_that_name_it() {
    let kinds = Registry::default().module(submissions()).alert_kinds();
    let (project, run) = (Uuid::nil(), Uuid::max());
    let finished = RunFinished {
        run_id: run,
        project_id: project,
        completed_at: OffsetDateTime::UNIX_EPOCH,
        trigger: Some("listing-removed".to_owned()),
    };
    let data = serde_json::to_value(&finished).unwrap_or_default();
    let envelope = ever_pinler_events::EventEnvelope {
        id: ever_pinler_core::id::EventId(Uuid::nil()),
        event_type: RunFinished::TYPE,
        occurred_at: OffsetDateTime::UNIX_EPOCH,
        workspace: None,
        record: Some(run),
        data,
        cause: None,
    };
    let event = RunFinished::TYPE;
    let occasions: Vec<(&str, Option<Occasion>)> = kinds
        .on(&event)
        .map(|one| {
            (
                one.decl.kind.as_str(),
                one.decl.occasion(&envelope).ok().flatten(),
            )
        })
        .collect();
    let expected = Occasion::of_run(project, run, OffsetDateTime::UNIX_EPOCH);
    assert_eq!(
        occasions,
        [
            ("listing-removed", Some(expected)),
            ("submissions-weekly", None)
        ]
    );
}
