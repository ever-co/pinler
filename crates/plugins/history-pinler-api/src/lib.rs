// SPDX-License-Identifier: Apache-2.0
//! Answers asked before, read from the runs of the live app through its public API.
//!
//! The account holds a read-only integration key of the live app and, for another install of it, the address of its
//! API. The answers come from `listRuns` (`GET /v1/projects/{id}/runs`), which gives each run with its observations;
//! the project is the id the live app gives it. No table of the live app is read any other way.

mod answers;
mod history;
mod wire;

use std::sync::Arc;

use ever_pinler_answer_history_api::AnswerHistory;
use ever_pinler_core::async_trait;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::Answer;
use ever_pinler_core::name::PluginId;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::host::HostHandle;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::{Plugin, Registrar};
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};

pub use self::history::PinlerHistory;
pub use self::wire::{BAD_ADDRESS, KEY_REFUSED};

/// The id of the plugin.
pub const PLUGIN_ID: PluginId = PluginId::from_static("ever.history.pinler-api");

/// The account field of the integration key.
pub const KEY_FIELD: &str = "apiKey";

/// The account field of the address of another install's API; empty for the live app.
pub const ADDRESS_FIELD: &str = "baseUrl";

/// The host of the live app's API.
pub const API_HOST: &str = "api.pinler.com";

/// The plugin.
#[derive(Debug, Clone, Copy, Default)]
pub struct PinlerApi;

#[async_trait]
impl Plugin for PinlerApi {
    fn manifest(&self) -> Manifest {
        let summary = "Reads the answers of the runs and schedules of a project in the live app.";
        let hosts = vec![
            HostRule::Named(API_HOST.to_owned()),
            HostRule::InSetting(ADDRESS_FIELD.to_owned()),
        ];
        Manifest::plugin(
            PLUGIN_ID,
            "Answers from Pinler",
            summary,
            Version::new(0, 1, 0),
        )
        .provides::<dyn AnswerHistory>()
        .credentials(credentials())
        .capability(Capability::Http(hosts))
        .capability(Capability::Secrets(vec![KEY_FIELD.to_owned()]))
    }

    fn register(&self, registrar: &mut Registrar) {
        registrar.provide::<dyn AnswerHistory>(|host| Ok(Arc::new(PinlerHistory::new(host))));
    }

    fn configured(&self, host: &HostHandle) -> Answer<()> {
        wire::Account::of(host).map(drop)
    }
}

/// The key, and the address of another install.
fn credentials() -> CredentialsSchema {
    let address = "Address of the API of another Pinler install, empty for the live app";
    CredentialsSchema::new(vec![
        CredentialField::secret(KEY_FIELD, "Read-only integration key"),
        CredentialField::plain(ADDRESS_FIELD, address).optional(),
    ])
}
