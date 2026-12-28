// SPDX-License-Identifier: Apache-2.0
//! Research providers that answer from files, under the stored ids of the old fixture providers: `metered-sample`,
//! `rank-archive-fixture`, `news-sample`, `video-sample` and `tenant-connection-fixture`.
//!
//! Each file in `fixtures/` gives a provider's manifest in the old shape, how it plans, and what it answers. A test may
//! load a file of its own with [`ResearchFake::from_file`]. Every plugin carries the fake mark, so a hosted server
//! refuses to start with it.

mod fixture;
mod provider;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::{Capability, Version};
use ever_pinler_research_provider_api::ResearchProvider;

pub use fixture::{CallsFrom, Fixture, Reply, RunError};
pub use provider::FileProvider;

/// The files of the built-in fakes, by stored id.
pub const FILES: [(&str, &str); 5] = [
    (
        "metered-sample",
        include_str!("../fixtures/metered-sample.json"),
    ),
    (
        "rank-archive-fixture",
        include_str!("../fixtures/rank-archive-fixture.json"),
    ),
    ("news-sample", include_str!("../fixtures/news-sample.json")),
    (
        "video-sample",
        include_str!("../fixtures/video-sample.json"),
    ),
    (
        "tenant-connection-fixture",
        include_str!("../fixtures/tenant-connection-fixture.json"),
    ),
];

/// A fake research provider and the plugin around it.
#[derive(Debug, Clone)]
pub struct ResearchFake {
    fixture: Fixture,
}

impl ResearchFake {
    /// The fake a file describes.
    ///
    /// # Errors
    ///
    /// When the file is no description of a fake provider, or contradicts itself.
    pub fn from_file(text: &str) -> Result<Self, String> {
        let fixture = Fixture::from_file(text)?;
        PluginId::parse(format!("ever.research.fake.{}", fixture.id))
            .map_err(|error| error.to_string())?;
        Ok(Self { fixture })
    }

    /// The built-in fake with this stored id.
    ///
    /// # Errors
    ///
    /// When there is none.
    pub fn built_in(id: &str) -> Result<Self, String> {
        let file = FILES.iter().find(|(stored, _)| *stored == id);
        let (_, text) = file.ok_or_else(|| format!("no fake research provider {id}"))?;
        Self::from_file(text)
    }

    /// Every built-in fake.
    ///
    /// # Errors
    ///
    /// When a file of this crate is wrong, which its tests show.
    pub fn all() -> Result<Vec<Self>, String> {
        FILES
            .iter()
            .map(|(_, text)| Self::from_file(text))
            .collect()
    }

    /// What its file says.
    #[must_use]
    pub const fn fixture(&self) -> &Fixture {
        &self.fixture
    }

    /// Its provider.
    #[must_use]
    pub fn provider(&self) -> Arc<dyn ResearchProvider> {
        Arc::new(FileProvider::new(self.fixture.clone()))
    }
}

#[async_trait]
impl Plugin for ResearchFake {
    fn manifest(&self) -> Manifest {
        let fixture = &self.fixture;
        let id = PluginId::parse(format!("ever.research.fake.{}", fixture.id));
        let id = id.unwrap_or_else(|_| PluginId::from_static("ever.research.fake"));
        let secrets: Vec<String> = fixture
            .credentials
            .fields
            .iter()
            .filter(|field| field.secret)
            .map(|field| field.name.clone())
            .collect();
        let summary = format!("Answers from a file as {} did, for tests.", fixture.id);
        let mut manifest =
            Manifest::plugin(id, fixture.name.clone(), summary, Version::new(0, 1, 0))
                .stored_as(fixture.id.clone())
                .offers::<dyn ResearchProvider>(fixture.offers.clone())
                .credentials(fixture.credentials.clone())
                .fake();
        if !secrets.is_empty() {
            manifest = manifest.capability(Capability::Secrets(secrets));
        }
        manifest
    }

    fn register(&self, registrar: &mut Registrar) {
        let fixture = self.fixture.clone();
        registrar.provide::<dyn ResearchProvider>(move |_| {
            Ok(Arc::new(FileProvider::new(fixture.clone())))
        });
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn each_built_in_fake_registers_what_its_manifest_says_under_the_old_id() {
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        let fakes = ResearchFake::all().expect("the files of this crate");
        let ids: Vec<String> = fakes
            .iter()
            .map(|fake| fake.manifest().saved_id().to_owned())
            .collect();
        let stored: Vec<&str> = FILES.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, stored);
        for fake in fakes {
            assert_eq!(registration_problems(&fake), Vec::<String>::new());
            let manifest = fake.manifest();
            assert!(manifest.fake);
            assert_eq!(
                manifest.problems(&platform),
                Vec::<String>::new(),
                "{}",
                manifest.saved_id()
            );
        }
    }

    #[test]
    fn a_file_that_contradicts_itself_is_refused_by_what_is_wrong() {
        let files = [
            (
                r#"{ "id": "x", "name": "X", "operations": {}, "answers": [{ "operation": "rank", "result": {} }] }"#,
                "an answer names the operation rank, which is not offered",
            ),
            (
                r#"{ "id": "x", "name": "X", "operations": { "rank": { "description": "d", "fields": [] } },
                     "answers": [{ "operation": "rank" }] }"#,
                "an answer of rank has a result or an error, and only one",
            ),
            (
                r#"{ "id": "x", "name": "X", "operations": {
                     "rank": { "metered": true, "metering": "per-call", "description": "d", "fields": [] } } }"#,
                "rank is counted per call and has no plan",
            ),
            (
                r#"{ "id": "Not An Id", "name": "X", "operations": {} }"#,
                "plugin id",
            ),
        ];
        for (file, problem) in files {
            let refused = ResearchFake::from_file(file).expect_err("a wrong file");
            assert!(refused.contains(problem), "{refused}");
        }
    }
}
