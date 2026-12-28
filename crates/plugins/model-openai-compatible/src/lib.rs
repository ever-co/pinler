// SPDX-License-Identifier: Apache-2.0
//! A model behind the chat interface many services share, for every caller that writes: a hosted service, a router,
//! or a server the workspace runs itself, such as one on this computer. The account names the address of the server,
//! the model, and a key when the server asks for one. The answer is streamed as it is written.
//!
//! As the old research chat allowed, plain http reaches only a server on this computer; any other server needs https,
//! so the key and the questions never cross a network unread.

mod failure;
mod server;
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

pub use failure::{
    BUSY, DECLINED, KEY_REFUSED, LOST, NO_ADDRESS, NO_ANSWER, NOT_REACHED, NOT_SECURE,
    RATE_LIMITED, REJECTED, TOO_SLOW, UNKNOWN_MODEL,
};
pub use server::Server;

/// The field of the account with the address of the server, the part before `/chat/completions`.
pub const ADDRESS_FIELD: &str = "address";
/// The field of the account with the key, for a server that asks for one.
pub const KEY_FIELD: &str = "apiKey";
/// The field of the account that names the model.
pub const MODEL_FIELD: &str = "model";
/// The variable that gives the whole installation the address.
pub const ADDRESS_VARIABLE: &str = "PINLER_MODEL_ADDRESS";
/// The variable that gives the whole installation the key.
pub const KEY_VARIABLE: &str = "PINLER_MODEL_API_KEY";
/// The variable that names the model of the whole installation.
pub const MODEL_VARIABLE: &str = "PINLER_MODEL";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct ModelOpenAiCompatible;

fn credentials() -> CredentialsSchema {
    let address = CredentialField::plain(
        ADDRESS_FIELD,
        "Address of the server, such as http://localhost:11434/v1",
    )
    .or_variable(ADDRESS_VARIABLE);
    let key = CredentialField::secret(KEY_FIELD, "API key, when the server asks for one")
        .optional()
        .or_variable(KEY_VARIABLE);
    let model = CredentialField::plain(MODEL_FIELD, "Model").or_variable(MODEL_VARIABLE);
    CredentialsSchema::new(vec![address, key, model])
}

#[async_trait]
impl Plugin for ModelOpenAiCompatible {
    fn manifest(&self) -> Manifest {
        let address = EnvVar::optional(
            ADDRESS_VARIABLE,
            "The address of the model server for the whole installation, the part before /chat/completions.",
        );
        let key = EnvVar::optional(
            KEY_VARIABLE,
            "The key of the model server for the whole installation, when it asks for one.",
        )
        .secret();
        let model = EnvVar::optional(
            MODEL_VARIABLE,
            "The model the whole installation writes with.",
        );
        Manifest::plugin(
            PluginId::from_static("ever.model.openai-compatible"),
            "Chat model server",
            "Writes with a model behind the chat interface many services share: a hosted service or a server of your own.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn ModelChat>()
        .credentials(credentials())
        .env(address)
        .env(key)
        .env(model)
        .capability(Capability::Http(vec![HostRule::InSetting(ADDRESS_FIELD.to_owned())]))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn ModelChat>(|host| Ok(Arc::new(Server::new(host))));
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_plugin_api::plugin::registration_problems;

    use super::*;

    #[test]
    fn it_registers_what_its_manifest_says() {
        assert_eq!(
            registration_problems(&ModelOpenAiCompatible),
            Vec::<String>::new()
        );
        let manifest = ModelOpenAiCompatible.manifest();
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        assert_eq!(manifest.problems(&platform), Vec::<String>::new());
        assert!(!manifest.fake);
        let filled = |names: &[&str]| {
            manifest
                .credentials
                .is_complete(&names.iter().copied().collect())
        };
        assert!(filled(&["address", "model"]));
        assert!(!filled(&["address", "apiKey"]));
    }
}
