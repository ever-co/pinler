// SPDX-License-Identifier: Apache-2.0
//! The bench of the fake: the sample repository, and every situation played by the fake itself.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_plugin_source_fake::{
    FakeHost, Next, SAMPLE_ABSENT, SAMPLE_CONTENT, SAMPLE_LOGIN, SAMPLE_PATH, SAMPLE_UPSTREAM,
};
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_source_control_api::testing::conformance::{Bench, Sample, Situation};

pub(crate) struct FakeBench(pub(crate) FakeHost);

#[async_trait]
impl Bench for FakeBench {
    fn source(&self) -> Arc<dyn SourceControl> {
        Arc::new(self.0.clone())
    }

    fn host(&self) -> String {
        "GitHub".to_owned()
    }

    fn sample(&self) -> Sample {
        Sample {
            upstream: SAMPLE_UPSTREAM.to_owned(),
            default_branch: "main".to_owned(),
            path: SAMPLE_PATH.to_owned(),
            content: SAMPLE_CONTENT.to_owned(),
            login: SAMPLE_LOGIN.to_owned(),
            absent: SAMPLE_ABSENT.to_owned(),
        }
    }

    async fn next(&self, situation: Situation) -> bool {
        let next = match situation {
            Situation::Unreachable => Next::Unreachable,
            Situation::Status(status) => Next::Status(status),
            Situation::Limited => Next::Limited,
            Situation::TooLarge => Next::TooLarge,
            Situation::Incomplete => Next::Incomplete,
            Situation::LoseAnswer => Next::LoseAnswer,
        };
        self.0.then(next);
        true
    }
}
