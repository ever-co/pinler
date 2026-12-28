// SPDX-License-Identifier: Apache-2.0
//! The parts of a workspace in memory: one source-control plugin, stored as `github`, with the account a test saves,
//! and a vault that seals by writing down whom it is for. A save holds at once, whether its transaction is kept or not.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{PartId, PluginId};
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::{AccountView, PartRefusal, PartView, Parts, Unavailable};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::settings::{CredentialField, CredentialsSchema};
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_test_utils::TEST_NOW;
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use serde_json::Map;

/// The fields of an account by their names.
type Fields = BTreeMap<String, String>;

/// The plugin and the accounts of every workspace.
pub(super) struct MemoryParts {
    manifest: Arc<Manifest>,
    accounts: Mutex<BTreeMap<WorkspaceId, Fields>>,
}

impl Default for MemoryParts {
    fn default() -> Self {
        let token = CredentialField::secret("token", "Personal access token");
        let login = CredentialField::plain("login", "Account").optional();
        let manifest = Manifest::plugin(
            PluginId::from_static("github"),
            "GitHub",
            "A made-up source-control host.",
            Version::new(0, 1, 0),
        )
        .provides::<dyn SourceControl>()
        .credentials(CredentialsSchema::new(vec![token, login]));
        Self {
            manifest: Arc::new(manifest),
            accounts: Mutex::new(BTreeMap::new()),
        }
    }
}

impl MemoryParts {
    fn accounts(&self) -> std::sync::MutexGuard<'_, BTreeMap<WorkspaceId, Fields>> {
        self.accounts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The fields a workspace saved, with the secrets.
    pub(super) fn saved(&self, workspace: WorkspaceId) -> Fields {
        self.accounts().get(&workspace).cloned().unwrap_or_default()
    }

    fn known(&self, part: &PartId) -> Result<(), PartRefusal> {
        if part != &self.manifest.id {
            return Err(PartRefusal::Unknown);
        }
        Ok(())
    }

    fn view(&self, fields: Option<&Fields>) -> PartView {
        let account = fields.map(|fields| AccountView {
            filled: fields.keys().cloned().collect(),
            shown: fields
                .iter()
                .filter(|(name, _)| name.as_str() == "login")
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            saved_at: TEST_NOW,
        });
        let configured = fields.is_some_and(|fields| fields.contains_key("token"));
        PartView {
            manifest: Arc::clone(&self.manifest),
            on: true,
            lock: None,
            configured,
            settings: Map::new(),
            takes_account: true,
            account,
            more_accounts: Vec::new(),
            lacks: None,
            uses_operators_account: false,
        }
    }
}

#[async_trait]
impl Parts for MemoryParts {
    async fn list(&self, scope: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        let accounts = self.accounts();
        Ok(vec![self.view(accounts.get(&scope.workspace()))])
    }

    async fn switch(&self, _: &TenantTxn, part: &PartId, _: bool) -> Result<(), PartRefusal> {
        self.known(part)
    }

    async fn set(
        &self,
        _: &TenantTxn,
        part: &PartId,
        _: Map<String, serde_json::Value>,
    ) -> Result<(), PartRefusal> {
        self.known(part)
    }

    async fn save_account(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        self.known(part)?;
        let unknown = fields
            .keys()
            .filter(|name| !["token", "login"].contains(&name.as_str()));
        let problems: Vec<FieldProblem> = unknown
            .map(|name| FieldProblem {
                path: name.clone(),
                message: "There is no such field.".to_owned(),
            })
            .collect();
        if !problems.is_empty() {
            return Err(PartRefusal::Invalid(problems));
        }
        let mut accounts = self.accounts();
        let account = accounts.entry(txn.scope().workspace()).or_default();
        for (name, value) in fields {
            match value {
                Some(value) => account.insert(name, value.reveal().to_owned()),
                None => account.remove(&name),
            };
        }
        accounts.retain(|_, fields| !fields.is_empty());
        Ok(())
    }

    async fn remove_account(&self, txn: &TenantTxn, part: &PartId) -> Result<(), PartRefusal> {
        self.known(part)?;
        self.accounts().remove(&txn.scope().workspace());
        Ok(())
    }
}

/// Seals by writing down whom it is for, so a test sees that accounts can be kept.
pub(super) struct OpenVault;

impl Vault for OpenVault {
    fn seal(&self, sealed_for: &SealedFor, value: &Secret) -> Result<Sealed, VaultError> {
        let text = format!("{sealed_for:?}\n{}", value.reveal());
        Ok(Sealed(text.into_bytes()))
    }

    fn open(&self, sealed_for: &SealedFor, value: &Sealed) -> Result<Secret, VaultError> {
        let text = String::from_utf8(value.0.clone()).map_err(|_| VaultError::DoesNotOpen)?;
        let whom = format!("{sealed_for:?}\n");
        let opened = text.strip_prefix(&whom).ok_or(VaultError::DoesNotOpen)?;
        Ok(Secret::new(opened))
    }
}
