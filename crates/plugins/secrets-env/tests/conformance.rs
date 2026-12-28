// SPDX-License-Identifier: Apache-2.0
//! The plugin on a map of made-up variables in place of the environment of the process.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::clock::FixedClock;
use ever_pinler_core::env::Env;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar, registration_problems};
use ever_pinler_plugin_secrets_env::SecretsEnv;
use ever_pinler_secrets_api::Secrets;
use ever_pinler_secrets_api::testing::conformance::{self, Bench};
use ever_pinler_test_utils::TEST_NOW;

struct EnvBench;

fn plugin(held: &[(&str, &str)]) -> SecretsEnv<HashMap<String, String>> {
    let source = held
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    SecretsEnv::new(Env::from_source(source.collect()))
}

#[async_trait]
impl Bench for EnvBench {
    fn secrets(&self, held: &[(&str, &str)]) -> Arc<dyn Secrets> {
        let plugin = plugin(held);
        let manifest = plugin.manifest();
        let host = HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW))).build();
        let mut registrar = Registrar::default();
        plugin.register(&mut registrar);
        let registration = registrar.into_registrations().remove(0);
        let built = (registration.factory)(host).expect("a provider");
        built.get::<dyn Secrets>().expect("secrets")
    }
}

#[tokio::test]
async fn it_keeps_the_rules_of_a_secrets_provider() {
    conformance::provider(&EnvBench).await;
}

#[tokio::test]
async fn a_value_is_trimmed_as_every_variable_is() {
    let secrets = EnvBench.secrets(&[("PINLER_SESSION_SECRET", "  made-up-0003 \n")]);
    let name = ever_pinler_secrets_api::SecretName::new("PINLER_SESSION_SECRET").expect("a name");
    let call = ever_pinler_test_utils::call_in(&ever_pinler_test_utils::two_workspaces()[0]);
    let found = secrets.read(&call, name).await.expect("an answer");
    assert_eq!(found.expect("a value").reveal(), "made-up-0003");
}

#[test]
fn the_plugin_declares_no_variable_of_its_own() {
    let plugin = plugin(&[]);
    let manifest = plugin.manifest();
    assert_eq!(
        manifest.problems(&Version::new(0, 1, 0)),
        Vec::<String>::new()
    );
    assert_eq!(registration_problems(&plugin), Vec::<String>::new());
    assert_eq!(manifest.env, []);
    assert_eq!(manifest.capabilities, []);
}
