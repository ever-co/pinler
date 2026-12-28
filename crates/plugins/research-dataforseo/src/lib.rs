// SPDX-License-Identifier: Apache-2.0
//! Search figures from DataForSEO, under the id `dataforseo` that saved work names.
//!
//! A workspace connects its own account, or works with the one of the operator where it may, and asks one question per
//! run. The overview of a few
//! keywords is for what the installation does for itself, such as the free keyword tool: it always works with the
//! operator's account, and it refuses to run with the one of a workspace.
//!
//! Every call is charged, so none is ever sent a second time: a connection that closes after the request, or an answer
//! that is late, ends the work with an error that says so.

mod operations;
mod overview;
mod place;
mod provider;
mod regions;
mod wire;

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

pub use provider::DataForSeoProvider;

/// The id saved work names the supplier by.
pub const STORED_ID: &str = "dataforseo";
/// The host every request goes to.
pub const HOST: &str = "api.dataforseo.com";
/// The field of the account that holds the login.
pub const LOGIN_FIELD: &str = "login";
/// The field of the account that holds the password.
pub const PASSWORD_FIELD: &str = "password";
/// The variable with the operator's login, as the old server read it.
pub const LOGIN_VARIABLE: &str = "DATAFORSEO_LOGIN";
/// The variable with the operator's password, as the old server read it.
pub const PASSWORD_VARIABLE: &str = "DATAFORSEO_PASSWORD";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct DataForSeo;

#[async_trait]
impl Plugin for DataForSeo {
    fn manifest(&self) -> Manifest {
        Manifest::plugin(
            PluginId::from_static("ever.research.dataforseo"),
            "DataForSEO",
            "Reads search volumes, positions and links from DataForSEO.",
            Version::new(0, 1, 0),
        )
        .stored_as(STORED_ID)
        .offers::<dyn ResearchProvider>(operations::offers())
        .credentials(CredentialsSchema::new(vec![
            CredentialField::plain(LOGIN_FIELD, "API login").or_variable(LOGIN_VARIABLE),
            CredentialField::secret(PASSWORD_FIELD, "API password").or_variable(PASSWORD_VARIABLE),
        ]))
        .env(login_variable())
        .env(password_variable())
        .capability(Capability::Http(vec![HostRule::Named(HOST.to_owned())]))
        .capability(Capability::Secrets(vec![PASSWORD_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar
            .provide::<dyn ResearchProvider>(|host| Ok(Arc::new(DataForSeoProvider::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }
}

fn login_variable() -> EnvVar {
    let about = "The DataForSEO login of the operator, for the free keyword tool and for every workspace that may use the \
                 operator's account.";
    EnvVar::optional(LOGIN_VARIABLE, about).kept_name()
}

fn password_variable() -> EnvVar {
    let about = "The API password that goes with DATAFORSEO_LOGIN.";
    EnvVar::optional(PASSWORD_VARIABLE, about)
        .secret()
        .kept_name()
}
