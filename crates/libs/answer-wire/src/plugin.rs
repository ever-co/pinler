// SPDX-License-Identifier: Apache-2.0
//! What a plugin of presets says in its manifest and registers.

use std::sync::{Arc, OnceLock};

use ever_pinler_answer_engine_api::AnswerEngine;
use ever_pinler_core::capability::{Capability, HostRule};
use ever_pinler_core::contract::CallError;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Registrar;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};

use crate::engine::WireEngine;
use crate::preset::{Preset, read_presets};

/// The preset files a plugin carries, read once.
pub struct BuiltIn {
    files: &'static [(&'static str, &'static str)],
    read: OnceLock<Result<Arc<Vec<Preset>>, String>>,
}

impl BuiltIn {
    /// The files, each a name and its text. A supplier is one file and its line here.
    #[must_use]
    pub const fn new(files: &'static [(&'static str, &'static str)]) -> Self {
        Self {
            files,
            read: OnceLock::new(),
        }
    }

    /// The names of the files.
    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.files.iter().map(|(name, _)| *name)
    }

    /// The presets.
    ///
    /// # Errors
    ///
    /// When a preset is wrong, which the tests of the plugin show.
    pub fn presets(&self) -> Result<Arc<Vec<Preset>>, String> {
        let read = self
            .read
            .get_or_init(|| read_presets(self.files).map(Arc::new));
        read.clone()
    }
}

/// The manifest of a plugin with what its presets need: an answer engine, a field per credential, the hosts of the
/// suppliers and the keys it reads.
#[must_use]
pub fn with_presets(manifest: Manifest, presets: &BuiltIn) -> Manifest {
    let presets = presets.presets().unwrap_or_default();
    manifest
        .provides::<dyn AnswerEngine>()
        .credentials(credentials(&presets))
        .capability(Capability::Http(hosts(&presets)))
        .capability(Capability::Secrets(secrets(&presets)))
}

/// Registers the engine over the presets.
pub fn provide(registrar: &mut Registrar, presets: &'static BuiltIn) {
    registrar.provide::<dyn AnswerEngine>(move |host| {
        let presets = presets
            .presets()
            .map_err(|log| CallError::halt("broken_presets", log))?;
        Ok(Arc::new(WireEngine::new(host, &presets)))
    });
}

/// One optional field per credential, and for each preset the fields that are enough on their own.
fn credentials(presets: &[Preset]) -> CredentialsSchema {
    let mut fields = Vec::new();
    for preset in presets {
        let title = &preset.title;
        if let Some(field) = &preset.address_field {
            fields.push(CredentialField::plain(field, format!("{title}: address")).optional());
        }
        if let Some(field) = &preset.key_field {
            fields.push(CredentialField::secret(field, format!("{title}: key")).optional());
        }
        if let Some(field) = &preset.models_field {
            let label = format!("{title}: models, separated by commas");
            fields.push(CredentialField::plain(field, label).optional());
        }
    }
    let mut schema = CredentialsSchema::new(fields);
    for preset in presets {
        let enough = if preset.key_optional {
            [&preset.address_field, &preset.models_field]
        } else {
            [&preset.key_field, &preset.address_field]
        };
        let names: Vec<&str> = enough.into_iter().flatten().map(String::as_str).collect();
        schema = schema.or_enough(&names);
    }
    schema
}

fn hosts(presets: &[Preset]) -> Vec<HostRule> {
    let named = presets
        .iter()
        .filter_map(|preset| preset.address.as_ref()?.host_str());
    let named = named.map(|host| HostRule::Named(host.to_owned()));
    let own = presets
        .iter()
        .filter_map(|preset| preset.address_field.clone());
    named.chain(own.map(HostRule::InSetting)).collect()
}

fn secrets(presets: &[Preset]) -> Vec<String> {
    presets
        .iter()
        .filter_map(|preset| preset.key_field.clone())
        .collect()
}
