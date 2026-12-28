// SPDX-License-Identifier: Apache-2.0
//! Secrets read from the environment of the server, under the names operators set today.
//!
//! The host asks for each secret a part declares, so this provider reads names it does not declare itself. A name
//! without the prefix `PINLER_` is one operators knew from before, and is read as it is. Values are trimmed, and an
//! empty one counts as none, as for every other variable.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::env::{Env, EnvVar, ProcessEnv, Source};
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_secrets_api::{SecretName, SecretValue, Secrets};

const PREFIX: &str = "PINLER_";

/// The plugin, reading from `S`: the environment of the process, or a map in a test.
#[derive(Debug, Clone, Copy, Default)]
pub struct SecretsEnv<S = ProcessEnv> {
    env: Env<S>,
}

impl SecretsEnv<ProcessEnv> {
    /// Reads the environment of the process.
    #[must_use]
    pub const fn process() -> Self {
        Self {
            env: Env::process(),
        }
    }
}

impl<S: Source> SecretsEnv<S> {
    /// Reads another source, for tests.
    pub const fn new(env: Env<S>) -> Self {
        Self { env }
    }
}

#[async_trait]
impl<S: Source + Clone + Send + Sync + 'static> Plugin for SecretsEnv<S> {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.secrets.env"),
            "Secrets from the environment",
            "Reads each secret variable from the environment of the server, under the name operators set.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn Secrets>()
    }

    fn register(&self, registrar: &mut Registrar) {
        let env = self.env.clone();
        registrar.provide::<dyn Secrets>(move |_| Ok(Arc::new(EnvSecrets { env: env.clone() })));
    }
}

struct EnvSecrets<S> {
    env: Env<S>,
}

#[async_trait]
impl<S: Source + Send + Sync> Secrets for EnvSecrets<S> {
    async fn read(&self, _: &Call, name: SecretName) -> Answer<Option<SecretValue>> {
        let name = name.as_str();
        let mut variable = EnvVar::optional(name, "a secret the host asked for").secret();
        if !name.starts_with(PREFIX) {
            variable = variable.kept_name();
        }
        let declared = self.env.declared(&[variable]).map_err(|problems| {
            let log = format!("{name} cannot be read: {} problems", problems.len());
            CallError::permanent("bad_name", log)
        })?;
        let value = declared.secret(name).cloned();
        Ok(value.map(SecretValue::from))
    }
}
