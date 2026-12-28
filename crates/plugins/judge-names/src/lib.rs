// SPDX-License-Identifier: Apache-2.0
//! The judge by name alone. Without a model key every company with a candidate counts as named, on its first
//! candidate, with no tone and nothing recommended, and the verdicts say so. The screens show "by name only" beside
//! every figure that rests on them.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::name::PluginId;
use ever_pinler_judge_model::{NAMES_VERSION, by_name_only};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_visibility_judge_api::{JudgeRequest, JudgeVersion, Judged, VisibilityJudge};

/// The version of this judge. It changes when the way it rules changes.
pub const VERSION: &str = NAMES_VERSION;

/// The judge.
#[derive(Debug, Clone, Copy, Default)]
pub struct NamesJudge;

#[async_trait]
impl VisibilityJudge for NamesJudge {
    async fn judge(&self, _: &Call, request: JudgeRequest) -> Answer<Judged> {
        Ok(by_name_only(&request))
    }

    async fn version(&self, _: &Call, _: Nothing) -> Answer<JudgeVersion> {
        Ok(JudgeVersion {
            version: VERSION.to_owned(),
            by_name_only: true,
        })
    }
}

/// The plugin around the judge.
#[derive(Debug, Clone, Copy, Default)]
pub struct JudgeNames;

#[async_trait]
impl Plugin for JudgeNames {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.judge.names"),
            "Judge by name only",
            "Counts every place a tracked name stands as a mention, without a model.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn VisibilityJudge>()
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn VisibilityJudge>(|_| Ok(Arc::new(NamesJudge)));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(registration_problems(&JudgeNames), Vec::<String>::new());
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(
            JudgeNames.manifest().problems(&platform),
            Vec::<String>::new()
        );
    }
}
