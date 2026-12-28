// SPDX-License-Identifier: Apache-2.0
//! The bench a plugin of presets runs the kit of answer engines on: every route of its presets, asked over recorded
//! exchanges, with the answer it should read from each.
#![expect(
    clippy::panic,
    reason = "only tests use this module, and a test stops where it fails"
)]

use std::collections::BTreeMap;
use std::sync::Arc;

use ever_pinler_answer_engine_api::testing::conformance::{self, Bench, Case, Ran};
use ever_pinler_answer_engine_api::{
    AnswerEngine, Asked, EMPTY_QUESTION, EngineAnswer, QuestionPlan, Route,
};
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::contract::Failure;
use ever_pinler_core::secret::Secret;
use ever_pinler_plugin_api::host::{Credentials, HostHandle};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Plugin;
use ever_pinler_plugin_api::testing::recorded::Recorded;
use ever_pinler_test_utils::TEST_NOW;

use crate::plugin::BuiltIn;
use crate::preset::Preset;

/// The question every route is asked.
pub const PROMPT: &str = "best salon booking app";

/// A plugin of presets on recorded exchanges.
pub struct PresetBench {
    engine: Arc<dyn AnswerEngine>,
    manifest: Manifest,
    routes: Vec<(Route, u32)>,
    answers: BTreeMap<String, EngineAnswer>,
    failures: Vec<Case>,
}

/// Panics with what went wrong: a bench that cannot be built stops the test.
fn broken(what: &str) -> ! {
    panic!("the bench cannot be built: {what}")
}

impl PresetBench {
    /// The engine of `plugin` for an account with `credentials`, answering from the exchanges in `exchanges`, with the
    /// answer of each route key in `answers`.
    #[must_use]
    pub fn new<P: Plugin>(
        plugin: &P,
        presets: &BuiltIn,
        credentials: &[(&str, &str)],
        exchanges: &str,
        answers: &str,
    ) -> Self {
        let manifest = plugin.manifest();
        let engine = engine(plugin, credentials, Recorded::from_files(&[exchanges]));
        let presets = presets.presets().unwrap_or_else(|problem| broken(&problem));
        let routes = presets
            .iter()
            .flat_map(|preset| routes(preset, credentials))
            .collect();
        let answers =
            serde_json::from_str(answers).unwrap_or_else(|error| broken(&error.to_string()));
        Self {
            engine,
            manifest,
            routes,
            answers,
            failures: Vec::new(),
        }
    }

    /// A question to `key` whose exchange fails as `failure` says.
    #[must_use]
    pub fn fails(mut self, name: &str, key: &str, prompt: &str, failure: Failure) -> Self {
        let case = Case::new(name, key, prompt)
            .plans(self.plan(key))
            .asks(Ran::Fails(failure));
        self.failures.push(case);
        self
    }

    /// The plan of a route: its price, the seconds its answers take, and whether it asks from its default place in
    /// the sample market of the kit.
    #[must_use]
    pub fn plan(&self, key: &str) -> QuestionPlan {
        let found = self.routes.iter().find(|(route, _)| route.id == key);
        let (route, seconds) = found.unwrap_or_else(|| broken(&format!("no route {key}")));
        QuestionPlan {
            price_micros: route.price.fast_micros,
            seconds: *seconds,
            default_place: !route.places.reaches(&conformance::sample_market().country),
        }
    }

    /// The keys of the routes.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.routes.iter().map(|(route, _)| route.id.as_str())
    }
}

fn routes(preset: &Preset, credentials: &[(&str, &str)]) -> Vec<(Route, u32)> {
    let wired = match &preset.models_field {
        Some(field) => {
            let filled = credentials.iter().find(|(name, _)| name == field);
            preset.named_routes(filled.map_or("", |(_, value)| value))
        }
        None => preset.routes.clone(),
    };
    let routes = wired
        .iter()
        .map(|route| (route.route(&preset.id), route.seconds()));
    routes.collect()
}

/// The engine `plugin` registers, for an account with `credentials` and a client that answers from `recorded`.
#[must_use]
pub fn engine<P: Plugin>(
    plugin: &P,
    credentials: &[(&str, &str)],
    recorded: Recorded,
) -> Arc<dyn AnswerEngine> {
    let values = credentials
        .iter()
        .map(|(name, value)| ((*name).to_owned(), Secret::new(*value)));
    let host = HostHandle::builder(plugin.manifest().id, Arc::new(FixedClock::at(TEST_NOW)))
        .credentials(Credentials::new(values.collect()))
        .outbound(Arc::new(recorded))
        .build();
    let mut registrar = ever_pinler_plugin_api::plugin::Registrar::default();
    plugin.register(&mut registrar);
    let registrations = registrar.into_registrations();
    let registration = registrations
        .first()
        .unwrap_or_else(|| broken("no registration"));
    let contract = (registration.factory)(host).unwrap_or_else(|error| broken(&error.log));
    contract
        .get::<dyn AnswerEngine>()
        .unwrap_or_else(|| broken("no answer engine"))
}

impl Bench for PresetBench {
    fn engine(&self) -> Arc<dyn AnswerEngine> {
        Arc::clone(&self.engine)
    }

    fn manifest(&self) -> Manifest {
        self.manifest.clone()
    }

    fn cases(&self) -> Vec<Case> {
        let mut cases: Vec<Case> = self
            .routes
            .iter()
            .map(|(route, _)| {
                let key = route.id.as_str();
                let missing = || broken(&format!("no answer for {key}"));
                let answer = self.answers.get(key).cloned().unwrap_or_else(missing);
                Case::new(key, key, PROMPT)
                    .plans(self.plan(key))
                    .asks(Ran::Asked(Asked::Answered { answer }))
            })
            .collect();
        cases.extend(self.failures.iter().cloned());
        if let Some((route, _)) = self.routes.first() {
            cases.push(Case::new("an empty question", &route.id, "  ").refuses(EMPTY_QUESTION));
        }
        cases
    }
}
