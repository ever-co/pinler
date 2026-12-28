// SPDX-License-Identifier: Apache-2.0
//! The models of Anthropic for every caller that writes: the chat, the article writer, the rewrite helper. They are
//! asked through the messages interface, with tools and with the answer streamed as it is written.
//!
//! The plugin keeps what the old writing model `claude` kept: its stored id, the fields `apiKey` and `model` of its
//! account, and the variables `ANTHROPIC_API_KEY` and `ANTHROPIC_MODEL` that give the whole installation an account. A
//! workspace that connects its own key uses that one.

mod claude;
mod failure;
mod stream;
mod wire;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PluginId;
use ever_pinler_model_api::ModelChat;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule, Version};

pub use claude::Claude;
pub use failure::{
    BILLING, BUSY, DECLINED, KEY_REFUSED, LOST, NO_ANSWER, NOT_REACHED, RATE_LIMITED, REJECTED,
    TOO_SLOW, UNKNOWN_MODEL,
};

/// The id the old writing model was stored under.
pub const STORED_ID: &str = "claude";
/// The model used when neither the request nor the account names one.
pub const DEFAULT_MODEL: &str = "claude-sonnet-5-5";
/// The host every request goes to.
pub const HOST: &str = "api.anthropic.com";
/// The field of the account that holds the key.
pub const KEY_FIELD: &str = "apiKey";
/// The field of the account that names the model.
pub const MODEL_FIELD: &str = "model";
/// The variable that gives the whole installation a key, as the old server read it.
pub const KEY_VARIABLE: &str = "ANTHROPIC_API_KEY";
/// The variable that names the model of the whole installation, as the old server read it.
pub const MODEL_VARIABLE: &str = "ANTHROPIC_MODEL";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModelAnthropic;

#[async_trait]
impl Plugin for ModelAnthropic {
    fn manifest(&self) -> Manifest {
        let key = CredentialField::secret(KEY_FIELD, "API key").or_variable(KEY_VARIABLE);
        let model_label = format!("Model, {DEFAULT_MODEL} when empty");
        let model = CredentialField::plain(MODEL_FIELD, model_label)
            .optional()
            .or_variable(MODEL_VARIABLE);
        let key_variable = EnvVar::optional(
            KEY_VARIABLE,
            "The key of Anthropic for the whole installation.",
        )
        .secret()
        .kept_name();
        let model_variable = EnvVar::optional(
            MODEL_VARIABLE,
            "The model of Anthropic for the whole installation.",
        )
        .kept_name();
        Manifest::plugin(
            PluginId::from_static("ever.model.anthropic"),
            "Claude",
            "Writes with the models of Anthropic, with tools and the answer streamed as it is written.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .provides::<dyn ModelChat>()
        .credentials(CredentialsSchema::new(vec![key, model]))
        .env(key_variable)
        .env(model_variable)
        .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ModelChat>(|host| Ok(Arc::new(Claude::new(host))));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says_under_the_old_id() {
        assert_eq!(registration_problems(&ModelAnthropic), Vec::<String>::new());
        let manifest = ModelAnthropic.manifest();
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert_eq!(manifest.saved_id(), "claude");
        assert!(!manifest.fake);
        let filled = |names: &[&str]| {
            manifest
                .credentials
                .is_complete(&names.iter().copied().collect())
        };
        assert!(filled(&["apiKey"]));
        assert!(!filled(&["model"]));
        let variables: Vec<Option<&str>> = manifest
            .credentials
            .fields
            .iter()
            .map(|field| field.variable.as_deref())
            .collect();
        assert_eq!(
            variables,
            [Some("ANTHROPIC_API_KEY"), Some("ANTHROPIC_MODEL")]
        );
        let labels: Vec<&str> = manifest
            .credentials
            .fields
            .iter()
            .map(|field| field.label.as_str())
            .collect();
        assert_eq!(labels, ["API key", "Model, claude-sonnet-5-5 when empty"]);
    }
}
