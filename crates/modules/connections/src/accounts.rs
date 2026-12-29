// SPDX-License-Identifier: Apache-2.0
//! The accounts of a workspace as the host keeps them, with what their last check found: which plugins are listed,
//! the id of each account, its label and its state.

use std::collections::BTreeMap;

use ever_pinler_connections_api::{Account, AccountId, AccountState};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PluginId;
use ever_pinler_module_api::{AccountView, PartView};
use ever_pinler_plugin_api::manifest::{Manifest, PartKind};
use serde::Serialize;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::{Builder, Uuid};

use crate::checks::{Model as Check, Verdict};

/// What a listed plugin is for, in the order the list shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
#[schema(as = ConnectionsProviderKind)]
pub(crate) enum Kind {
    /// It runs research.
    Research,
    /// It asks answer engines.
    Answers,
    /// It writes with a model.
    Writing,
    /// It reads search, visit or social performance.
    SiteData,
    /// It reads and changes repositories.
    Code,
}

const KINDS: [(&str, Kind); 6] = [
    ("research.provider", Kind::Research),
    ("answer.engine", Kind::Answers),
    ("model.chat", Kind::Writing),
    ("site.source", Kind::SiteData),
    ("social.source", Kind::SiteData),
    ("source.control", Kind::Code),
];

/// What a plugin is for, by the first contract it fills that this list knows.
pub(crate) fn kind_of(manifest: &Manifest) -> Option<Kind> {
    let mut contracts = manifest.provides.iter();
    contracts.find_map(|one| {
        let name = one.contract.name.as_str();
        KINDS
            .iter()
            .find(|(contract, _)| *contract == name)
            .map(|(_, kind)| *kind)
    })
}

/// Whether the providers page lists a part: a plugin of a known kind that runs research, or that works with an account
/// the workspace can save.
pub(crate) fn is_listed(part: &PartView) -> bool {
    if part.manifest.kind != PartKind::Plugin {
        return false;
    }
    match kind_of(&part.manifest) {
        Some(Kind::Research) => true,
        Some(_) => part.takes_account,
        None => false,
    }
}

/// The id of the first account of a plugin in a workspace. The host gives it none, so it is made from both: it stays
/// the same however often the account is saved again.
pub(crate) fn first_account(workspace: WorkspaceId, plugin: &str) -> AccountId {
    let mut hash = Sha256::new();
    hash.update(b"connections.first-account\0");
    hash.update(workspace.uuid().as_bytes());
    hash.update(b"\0");
    hash.update(plugin.as_bytes());
    let digest = hash.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    AccountId(Builder::from_custom_bytes(bytes).into_uuid())
}

/// What a person recognises the first account by: its first value that is no secret, else the name of the plugin.
fn label_of(manifest: &Manifest, account: &AccountView) -> String {
    let fields = manifest.credentials.fields.iter();
    let mut plain = fields.filter(|field| !field.secret);
    let shown = plain.find_map(|field| account.shown.get(&field.name));
    shown.map_or_else(|| manifest.title.clone(), Clone::clone)
}

/// The state of an account saved at this time, with the sentence of a refusal.
pub(crate) fn state_of(
    on: bool,
    saved_at: OffsetDateTime,
    check: Option<&Check>,
) -> (AccountState, Option<String>) {
    if !on {
        return (AccountState::Off, None);
    }
    let current = check.filter(|check| check.checked_at >= saved_at);
    match current {
        None => (AccountState::Unchecked, None),
        Some(check) if check.verdict == Verdict::Works => (AccountState::Works, None),
        Some(check) => (AccountState::Refused, check.sentence.clone()),
    }
}

fn account(
    id: AccountId,
    plugin: &PluginId,
    label: String,
    on: bool,
    saved: &AccountView,
    checks: &BTreeMap<Uuid, Check>,
) -> Account {
    let (state, refusal) = state_of(on, saved.saved_at, checks.get(&id.0));
    Account {
        id,
        plugin: plugin.clone(),
        label,
        state,
        refusal,
        connected_at: saved.saved_at,
    }
}

/// Every account a workspace saved for a plugin: the first one, then those beside it.
pub(crate) fn of_part(
    workspace: WorkspaceId,
    part: &PartView,
    checks: &BTreeMap<Uuid, Check>,
) -> Vec<Account> {
    let Ok(plugin) = PluginId::parse(part.manifest.id.as_str().to_owned()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if let Some(saved) = &part.account {
        let id = first_account(workspace, plugin.as_str());
        let label = label_of(&part.manifest, saved);
        found.push(account(id, &plugin, label, part.on, saved, checks));
    }
    for more in &part.more_accounts {
        let label = more.label.clone();
        let id = AccountId(more.id);
        found.push(account(id, &plugin, label, part.on, &more.account, checks));
    }
    found
}

/// Every account of the workspace on the listed plugins, the oldest first, then by id.
pub(crate) fn of_workspace(
    workspace: WorkspaceId,
    parts: &[PartView],
    checks: &BTreeMap<Uuid, Check>,
) -> Vec<Account> {
    let listed = parts.iter().filter(|part| is_listed(part));
    let mut every: Vec<Account> = listed
        .flat_map(|part| of_part(workspace, part, checks))
        .collect();
    every.sort_by_key(|account| (account.connected_at, account.id));
    every
}

#[cfg(test)]
mod tests {
    use ever_pinler_test_utils::{TEST_NOW, two_workspaces};
    use time::Duration;

    use super::*;

    fn check(verdict: Verdict, at: OffsetDateTime) -> Check {
        Check {
            workspace_id: Uuid::nil(),
            id: Uuid::nil(),
            plugin: "ever.site-source.fake".to_owned(),
            verdict,
            sentence: (verdict == Verdict::Refused).then(|| "The key was refused.".to_owned()),
            checked_at: at,
        }
    }

    #[test]
    fn a_check_older_than_the_last_save_says_nothing() {
        let saved = TEST_NOW;
        let before = check(Verdict::Refused, saved - Duration::minutes(1));
        let after = check(Verdict::Refused, saved);
        let works = check(Verdict::Works, saved + Duration::minutes(1));
        assert_eq!(
            state_of(true, saved, Some(&before)),
            (AccountState::Unchecked, None)
        );
        let refused = Some("The key was refused.".to_owned());
        assert_eq!(
            state_of(true, saved, Some(&after)),
            (AccountState::Refused, refused)
        );
        assert_eq!(
            state_of(true, saved, Some(&works)),
            (AccountState::Works, None)
        );
        assert_eq!(
            state_of(false, saved, Some(&works)),
            (AccountState::Off, None)
        );
        assert_eq!(state_of(true, saved, None), (AccountState::Unchecked, None));
    }

    #[test]
    fn the_first_account_keeps_its_id_and_differs_by_workspace_and_plugin() {
        let [acme, birch] = two_workspaces();
        let once = first_account(acme.id, "ever.site-source.fake");
        assert_eq!(once, first_account(acme.id, "ever.site-source.fake"));
        assert_ne!(once, first_account(birch.id, "ever.site-source.fake"));
        assert_ne!(once, first_account(acme.id, "ever.site-source.fakes"));
    }
}
