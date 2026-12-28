// SPDX-License-Identifier: Apache-2.0
//! Research through four services that search the web and answer in their own words: Brave Answers, Exa, Grok with its
//! web search, and You.com. Each is a plugin of its own with an account of its own, and all four offer the same: one
//! question, the answer to it, and the pages it stands on.
//!
//! Each file under `services` knows one of them: where it is asked, with which body, and how its answer is read. A
//! question is paid for when it arrives, so it is sent once.
//!
//! The plugins keep what the old providers kept: their stored ids, the fields of their accounts, and the variables that
//! give the whole installation an account.

mod answers;
mod provider;
mod services;

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_plugin_api::{Capability, EnvVar, HostRule, Version};
use ever_pinler_research_provider_api::ResearchProvider;

use crate::provider::ServiceProvider;
use crate::services::{brave, exa, grok, you};

/// The field of every account that holds the key.
pub const KEY_FIELD: &str = "apiKey";
/// The field of an account at Grok that names the model. Without one the model of the whole installation is asked.
pub const MODEL_FIELD: &str = "model";

/// One of the services, as a plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerService {
    /// Brave Answers. Its answer comes as a stream, with the sources and the cost inside the text.
    Brave,
    /// Exa. It says what an answer cost.
    Exa,
    /// Grok with its web search, through a model that can search.
    Grok,
    /// You.com. It numbers its sources in the text.
    You,
}

/// What is known about a service before it is asked.
pub(crate) struct Service {
    /// The id its old provider was stored under, which is also the name of the engine in a result.
    pub(crate) id: &'static str,
    pub(crate) name: &'static str,
    /// The one host its requests go to.
    pub(crate) host: &'static str,
    /// The variable that gives the whole installation a key, as the old server read it.
    pub(crate) key_variable: &'static str,
    /// What sets it apart, for the list of plugins.
    summary: &'static str,
}

impl AnswerService {
    /// All of them.
    pub const ALL: [Self; 4] = [Self::Brave, Self::Exa, Self::Grok, Self::You];

    pub(crate) const fn known(self) -> Service {
        match self {
            Self::Brave => Service {
                id: "brave-answers",
                name: "Brave Answers",
                host: brave::HOST,
                key_variable: "BRAVE_API_KEY",
                summary: "Asks Brave Answers a question in the place and the language of the project, and reads the answer, its sources and its cost.",
            },
            Self::Exa => Service {
                id: "exa-answer",
                name: "Exa Answer",
                host: exa::HOST,
                key_variable: "EXA_API_KEY",
                summary: "Asks Exa a question, and reads the answer, its sources and its cost.",
            },
            Self::Grok => Service {
                id: "grok-search",
                name: "Grok Web Search",
                host: grok::HOST,
                key_variable: "XAI_API_KEY",
                summary: "Asks a Grok model that searches the web, and reads the answer and its sources.",
            },
            Self::You => Service {
                id: "you-research",
                name: "You.com Research",
                host: you::HOST,
                key_variable: "YOU_API_KEY",
                summary: "Asks You.com for a short research, and reads the answer and its sources.",
            },
        }
    }

    fn plugin_id(self) -> PluginId {
        match self {
            Self::Brave => PluginId::from_static("ever.research.brave-answers"),
            Self::Exa => PluginId::from_static("ever.research.exa-answer"),
            Self::Grok => PluginId::from_static("ever.research.grok-search"),
            Self::You => PluginId::from_static("ever.research.you-research"),
        }
    }

    /// The variable with the model for the whole installation, where a service needs one.
    const fn model_variable(self) -> Option<&'static str> {
        match self {
            Self::Grok => Some(grok::MODEL_VARIABLE),
            Self::Brave | Self::Exa | Self::You => None,
        }
    }
}

#[async_trait]
impl Plugin for AnswerService {
    fn manifest(&self) -> Manifest {
        let service = self.known();
        let key = CredentialField::secret(KEY_FIELD, "API key").or_variable(service.key_variable);
        let about_key = format!("The key of {} for the whole installation.", service.name);
        let key_variable = EnvVar::optional(service.key_variable, about_key);
        let mut fields = vec![key];
        let mut manifest = Manifest::plugin(
            self.plugin_id(),
            service.name,
            service.summary,
            Version::new(0, 1, 0),
        )
        .stored_as(service.id)
        .offers::<dyn ResearchProvider>(vec![answers::offer(service.name)])
        .env(key_variable.secret().kept_name())
        .capability(Capability::Http(vec![HostRule::Named(
            service.host.to_owned(),
        )]))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]));
        if let Some(variable) = self.model_variable() {
            // The variable is not the one of the field, or a workspace with a key of its own could not see it.
            let model = CredentialField::plain(MODEL_FIELD, "Search-enabled model");
            fields.push(model.optional());
            let about_model = format!(
                "The model of {} that searches, for the whole installation.",
                service.name
            );
            manifest = manifest.env(EnvVar::optional(variable, about_model).kept_name());
        }
        manifest.credentials(CredentialsSchema::new(fields))
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        match self {
            Self::Grok => grok::model(host).map(drop),
            Self::Brave | Self::Exa | Self::You => Ok(()),
        }
    }

    fn register(&self, registrar: &mut Registrar) {
        let service = *self;
        registrar.provide::<dyn ResearchProvider>(move |host| {
            Ok(Arc::new(ServiceProvider::new(service, host)))
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::clock::FixedClock;
    use ever_pinler_core::env::Env;
    use ever_pinler_core::secret::Secret;
    use ever_pinler_plugin_api::host::Credentials;
    use ever_pinler_plugin_api::plugin::registration_problems;
    use ever_pinler_test_utils::TEST_NOW;

    use super::*;

    #[test]
    fn each_registers_what_its_manifest_says_under_the_old_id() {
        let platform = Version::parse(ever_pinler_core::PLATFORM_VERSION).expect("a version");
        for service in AnswerService::ALL {
            assert_eq!(registration_problems(&service), Vec::<String>::new());
            let manifest = service.manifest();
            assert_eq!(manifest.problems(&platform), Vec::<String>::new());
            assert_eq!(manifest.saved_id(), service.known().id);
            assert!(!manifest.fake);
        }
    }

    /// The handle of an account with a key, and with these models of the account and of the operator.
    fn handle(service: AnswerService, own: Option<&str>, operators: Option<&str>) -> HostHandle {
        let manifest = service.manifest();
        let set = operators.map(|model| (grok::MODEL_VARIABLE.to_owned(), model.to_owned()));
        let env = Env::from_source(set.into_iter().collect::<HashMap<String, String>>());
        let env = env.declared(&manifest.env).expect("the declared variables");
        let key = (KEY_FIELD.to_owned(), Secret::new("made-up-key"));
        let own = own.map(|model| (MODEL_FIELD.to_owned(), Secret::new(model)));
        let account = std::iter::once(key).chain(own).collect();
        HostHandle::builder(manifest.id, Arc::new(FixedClock::at(TEST_NOW)))
            .env(env)
            .credentials(Credentials::new(account))
            .build()
    }

    #[test]
    fn a_key_is_a_whole_account() {
        for service in AnswerService::ALL {
            let credentials = service.manifest().credentials;
            let with_a_key = [KEY_FIELD].into_iter().collect();
            assert!(credentials.is_complete(&with_a_key), "{service:?}");
        }
    }

    #[test]
    fn grok_asks_the_model_of_the_operator_where_the_account_names_none() {
        let model = |own, operators| {
            let host = handle(AnswerService::Grok, own, operators);
            assert_eq!(AnswerService::Grok.configured(&host), Ok(()));
            grok::model(&host).map(str::to_owned)
        };
        assert_eq!(model(None, Some("grok-4")), Ok("grok-4".to_owned()));
        let own = model(Some("grok-3"), Some("grok-4"));
        assert_eq!(own, Ok("grok-3".to_owned()));
    }

    #[test]
    fn grok_without_a_model_says_that_it_needs_one() {
        let sentence = "Configure a Grok model that supports web search.";
        for service in AnswerService::ALL {
            let needs = service.configured(&handle(service, None, None)).err();
            let needs = needs.and_then(|error| error.person);
            let expected = (service == AnswerService::Grok).then(|| sentence.to_owned());
            assert_eq!(needs, expected, "{service:?}");
        }
    }
}
