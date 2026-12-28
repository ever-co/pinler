// SPDX-License-Identifier: Apache-2.0
//! The parts of every workspace in memory: a research supplier that needs no key, a supplier of visit data with a key,
//! one of search data that signs in, a code host, a writing model without an account, and a mail plugin and page rules no
//! list shows.
//! A save holds at once, whether its transaction is kept or not, and is dated by the clock of the parts.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::id::{IdGenerator as _, WorkspaceId};
use ever_pinler_core::name::{PartId, PluginId};
use ever_pinler_core::problem::FieldProblem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_model_api::ModelChat;
use ever_pinler_module_api::{
    AccountView, MoreAccountView, PartRefusal, PartView, Parts, Unavailable,
};
use ever_pinler_page_rule_api::{OPT_IN_LIST, PageRules};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::{Manifest, Metering, Offer};
use ever_pinler_plugin_api::settings::{
    Choices, CredentialField, CredentialsSchema, Field, SettingsSchema,
};
use ever_pinler_research_provider_api::ResearchProvider;
use ever_pinler_site_source_api::SiteSource;
use ever_pinler_source_control_api::SourceControl;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use uuid::Uuid;

pub(crate) const RESEARCH: PluginId = PluginId::from_static("ever.research.made-up");
pub(crate) const VISITS: PluginId = PluginId::from_static("ever.site-source.made-up-visits");
pub(crate) const SEARCH: PluginId = PluginId::from_static("ever.site-source.made-up-search");
pub(crate) const CODE: PluginId = PluginId::from_static("ever.source.made-up");
const MODEL: PluginId = PluginId::from_static("ever.model.made-up");
const MAIL: PluginId = PluginId::from_static("ever.mail.made-up");
pub(crate) const RULES: PluginId = PluginId::from_static("ever.rule.made-up");

/// The fields of an account by their names.
pub(crate) type Fields = BTreeMap<String, String>;

/// One account as it was saved.
#[derive(Debug, Clone)]
struct Saved {
    fields: Fields,
    at: OffsetDateTime,
}

/// What one workspace did with one plugin.
#[derive(Debug, Clone, Default)]
struct Kept {
    on: Option<bool>,
    first: Option<Saved>,
    lacks: Option<String>,
    more: Vec<(Uuid, String, Saved)>,
}

/// Every plugin and what every workspace did with it.
pub(crate) struct ManyParts {
    plugins: Vec<Arc<Manifest>>,
    kept: Mutex<BTreeMap<(WorkspaceId, PartId), Kept>>,
    now: Mutex<OffsetDateTime>,
    ids: CountedIds,
}

fn made_up(id: PluginId, title: &str, summary: &str) -> Manifest {
    Manifest::plugin(id, title, summary, Version::new(0, 1, 0))
}

fn keyword_ideas() -> Offer {
    let mut offer = Offer::new("keyword-ideas", "Keyword ideas for a seed term.");
    let seed = Field::text("seed", "Seed keyword").required();
    let rule = Choices::FromHost(OPT_IN_LIST.to_owned());
    let rule = Field::select("rule", "Optional page rule", rule);
    offer.fields = SettingsSchema::new(vec![seed, rule]);
    offer.metering = Metering::PerCall;
    offer
}

impl Default for ManyParts {
    fn default() -> Self {
        let research = made_up(RESEARCH, "Made-up research", "Keyword ideas from a file.")
            .stored_as("made-up-research")
            .offers::<dyn ResearchProvider>(vec![keyword_ideas()]);
        let visits = made_up(VISITS, "Made-up visits", "Visits of a made-up site.")
            .provides::<dyn SiteSource>()
            .credentials(CredentialsSchema::new(vec![
                CredentialField::plain("siteUrl", "Site address"),
                CredentialField::secret("apiKey", "API key"),
            ]));
        let search = made_up(SEARCH, "Made-up search", "Searches of a made-up site.")
            .provides::<dyn SiteSource>()
            .credentials(CredentialsSchema::new(vec![
                CredentialField::plain("account", "Account"),
                CredentialField::secret("refreshToken", "Sign-in"),
            ]));
        let code = made_up(CODE, "Made-up code host", "Repositories of a made-up host.")
            .stored_as("github")
            .provides::<dyn SourceControl>()
            .credentials(CredentialsSchema::new(vec![CredentialField::secret(
                "token",
                "Personal access token",
            )]));
        let model =
            made_up(MODEL, "Made-up model", "Writes from a file.").provides::<dyn ModelChat>();
        let mail = made_up(MAIL, "Made-up mail", "Sends nothing.").credentials(
            CredentialsSchema::new(vec![CredentialField::secret("password", "Password")]),
        );
        let rules = made_up(RULES, "Made-up rules", "Judges pages.").offers::<dyn PageRules>(vec![
            Offer::new("always", "Judges every page."),
            Offer::new("chosen", "Judges when it was chosen.").opt_in(),
        ]);
        let plugins = [research, visits, search, code, model, mail, rules];
        Self {
            plugins: plugins.into_iter().map(Arc::new).collect(),
            kept: Mutex::new(BTreeMap::new()),
            now: Mutex::new(TEST_NOW),
            ids: CountedIds::default(),
        }
    }
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ManyParts {
    /// From now on, saves are dated at this time.
    pub(crate) fn saves_at(&self, at: OffsetDateTime) {
        *locked(&self.now) = at;
    }

    /// The fields of the first account a workspace saved for a plugin, with the secrets.
    pub(crate) fn saved(&self, workspace: WorkspaceId, plugin: &PluginId) -> Fields {
        let kept = locked(&self.kept);
        let one = kept.get(&(workspace, plugin.clone().into()));
        let first = one.and_then(|one| one.first.as_ref());
        first.map_or_else(Fields::new, |saved| saved.fields.clone())
    }

    /// A workspace switches a plugin off that the list does not show.
    pub(crate) fn switch_off(&self, workspace: WorkspaceId, plugin: &PluginId) {
        let mut kept = locked(&self.kept);
        let one = kept.entry((workspace, plugin.clone().into())).or_default();
        one.on = Some(false);
    }

    /// Whether a workspace switched a plugin on or off, if it did.
    pub(crate) fn switched(&self, workspace: WorkspaceId, plugin: &PluginId) -> Option<bool> {
        let kept = locked(&self.kept);
        kept.get(&(workspace, plugin.clone().into()))
            .and_then(|one| one.on)
    }

    /// Saves an account beside the first one, as the host would.
    pub(crate) fn add_more(
        &self,
        workspace: WorkspaceId,
        plugin: &PluginId,
        label: &str,
        fields: Fields,
    ) -> Uuid {
        let id = self.ids.next();
        let at = *locked(&self.now);
        let mut kept = locked(&self.kept);
        let one = kept.entry((workspace, plugin.clone().into())).or_default();
        one.more.push((id, label.to_owned(), Saved { fields, at }));
        id
    }

    /// Lets a plugin of a workspace say what it needs beside its account.
    pub(crate) fn lacks(&self, workspace: WorkspaceId, plugin: &PluginId, sentence: &str) {
        let mut kept = locked(&self.kept);
        let one = kept.entry((workspace, plugin.clone().into())).or_default();
        one.lacks = Some(sentence.to_owned());
    }

    fn manifest(&self, part: &PartId) -> Result<&Arc<Manifest>, PartRefusal> {
        let mut plugins = self.plugins.iter();
        plugins
            .find(|one| &one.id == part)
            .ok_or(PartRefusal::Unknown)
    }

    fn view(manifest: &Arc<Manifest>, kept: Option<&Kept>) -> PartView {
        let fields = &manifest.credentials.fields;
        let takes_account = !fields.is_empty();
        let shown_of = |saved: &Saved| AccountView {
            filled: saved.fields.keys().cloned().collect(),
            shown: saved
                .fields
                .iter()
                .filter(|(name, _)| {
                    fields
                        .iter()
                        .any(|field| &field.name == *name && !field.secret)
                })
                .map(|(name, value)| (name.clone(), value.clone()))
                .collect(),
            saved_at: saved.at,
        };
        let first = kept.and_then(|kept| kept.first.as_ref());
        let is_filled = |name: &String| first.is_some_and(|saved| saved.fields.contains_key(name));
        let mut required = fields.iter().filter(|field| field.required);
        let lacks = kept.and_then(|kept| kept.lacks.clone());
        let configured = lacks.is_none() && required.all(|field| is_filled(&field.name));
        let more = kept.map_or(&[][..], |kept| kept.more.as_slice());
        PartView {
            manifest: Arc::clone(manifest),
            on: kept.and_then(|kept| kept.on).unwrap_or(true),
            lock: None,
            configured,
            settings: Map::new(),
            takes_account,
            account: first.map(shown_of),
            more_accounts: more
                .iter()
                .map(|(id, label, saved)| MoreAccountView {
                    id: *id,
                    label: label.clone(),
                    account: shown_of(saved),
                })
                .collect(),
            lacks,
            uses_operators_account: false,
        }
    }
}

#[async_trait]
impl Parts for ManyParts {
    async fn list(&self, scope: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        let kept = locked(&self.kept);
        let views = self.plugins.iter().map(|manifest| {
            let one = kept.get(&(scope.workspace(), manifest.id.clone()));
            Self::view(manifest, one)
        });
        Ok(views.collect())
    }

    async fn switch(&self, txn: &TenantTxn, part: &PartId, on: bool) -> Result<(), PartRefusal> {
        self.manifest(part)?;
        let mut kept = locked(&self.kept);
        let one = kept
            .entry((txn.scope().workspace(), part.clone()))
            .or_default();
        one.on = Some(on);
        Ok(())
    }

    async fn set(
        &self,
        _: &TenantTxn,
        part: &PartId,
        _: Map<String, Value>,
    ) -> Result<(), PartRefusal> {
        self.manifest(part).map(drop)
    }

    async fn save_account(
        &self,
        txn: &TenantTxn,
        part: &PartId,
        fields: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        let manifest = self.manifest(part)?;
        let known = &manifest.credentials.fields;
        let unknown = fields
            .keys()
            .filter(|name| !known.iter().any(|field| &field.name == *name));
        let problems: Vec<FieldProblem> = unknown
            .map(|name| FieldProblem {
                path: name.clone(),
                message: "There is no such field.".to_owned(),
            })
            .collect();
        if !problems.is_empty() {
            return Err(PartRefusal::Invalid(problems));
        }
        let at = *locked(&self.now);
        let mut kept = locked(&self.kept);
        let one = kept
            .entry((txn.scope().workspace(), part.clone()))
            .or_default();
        let saved = one.first.take();
        let mut saved = saved.map_or_else(Fields::new, |saved| saved.fields);
        for (name, value) in fields {
            match value {
                Some(value) => saved.insert(name, value.reveal().to_owned()),
                None => saved.remove(&name),
            };
        }
        one.first = (!saved.is_empty()).then_some(Saved { fields: saved, at });
        Ok(())
    }

    async fn remove_account(&self, txn: &TenantTxn, part: &PartId) -> Result<(), PartRefusal> {
        self.manifest(part)?;
        let mut kept = locked(&self.kept);
        if let Some(one) = kept.get_mut(&(txn.scope().workspace(), part.clone())) {
            one.first = None;
        }
        Ok(())
    }
}

/// Seals by writing down whom it is for, so a test sees that accounts can be kept.
pub(crate) struct OpenVault;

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
