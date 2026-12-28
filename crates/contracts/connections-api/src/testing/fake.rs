// SPDX-License-Identifier: Apache-2.0
//! `connections` in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::problem::Problem;
use ever_pinler_test_utils::{CountedIds, TEST_NOW};
use time::Duration;

use crate::{
    Account, AccountId, AccountQuery, AccountRefused, AccountState, ConnectKind, ConnectLink,
    ConnectLinkAsk, Connections, account_not_found, check_back_to, checked_sentence,
};

#[derive(Default)]
struct Kept {
    accounts: BTreeMap<AccountId, (WorkspaceId, Account)>,
    sign_in: BTreeSet<PluginId>,
}

/// The service of `connections` without a database. A copy shares the same accounts.
#[derive(Clone, Default)]
pub struct FakeConnections(Arc<Mutex<Kept>>);

impl FakeConnections {
    /// No account yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an account that works for a plugin of a workspace, connected a minute after the one before.
    pub fn add(&self, workspace: WorkspaceId, plugin: PluginId, label: &str) -> AccountId {
        let mut kept = self.kept();
        let count = kept.accounts.len() as u64;
        let id = AccountId(CountedIds::nth(0xC0_0000 + count));
        let minutes = i64::try_from(count).unwrap_or(i64::MAX);
        let account = Account {
            id,
            plugin,
            label: label.to_owned(),
            state: AccountState::Works,
            refusal: None,
            connected_at: TEST_NOW + Duration::minutes(minutes),
        };
        kept.accounts.insert(id, (workspace, account));
        id
    }

    /// A person connects an account for this plugin with a sign-in at the service.
    pub fn signs_in(&self, plugin: PluginId) {
        self.kept().sign_in.insert(plugin);
    }

    /// An account as it is now, of any workspace.
    #[must_use]
    pub fn account(&self, id: AccountId) -> Option<Account> {
        let kept = self.kept();
        kept.accounts.get(&id).map(|(_, account)| account.clone())
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl std::fmt::Debug for FakeConnections {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "FakeConnections({})", self.kept().accounts.len())
    }
}

#[async_trait]
impl Connections for FakeConnections {
    async fn accounts(&self, call: &Call, query: AccountQuery) -> Answer<Vec<Account>> {
        let workspace = call.scope()?.workspace();
        let kept = self.kept();
        let own = kept.accounts.values();
        let own = own.filter(|(owner, _)| *owner == workspace);
        let own = own.map(|(_, account)| account);
        let wanted = own.filter(|account| {
            let plugin = query.plugin.as_ref();
            plugin.is_none_or(|plugin| *plugin == account.plugin)
        });
        let mut found: Vec<Account> = wanted.cloned().collect();
        found.sort_by_key(|account| (account.connected_at, account.id));
        Ok(found)
    }

    async fn connect_link(
        &self,
        _: &Call,
        ask: ConnectLinkAsk,
    ) -> Answer<Result<ConnectLink, Problem>> {
        if let Err(refused) = check_back_to(&ask.back_to) {
            return Ok(Err(refused));
        }
        let signs_in = self.kept().sign_in.contains(&ask.plugin);
        let link = if signs_in {
            ConnectLink {
                address: format!("/connections/{}/sign-in", ask.plugin),
                kind: ConnectKind::SignIn,
            }
        } else {
            ConnectLink {
                address: format!("/settings/plugins/{}/account", ask.plugin),
                kind: ConnectKind::AccountForm,
            }
        };
        Ok(Ok(link))
    }

    async fn refused(
        &self,
        call: &Call,
        refusal: AccountRefused,
    ) -> Answer<Result<Account, Problem>> {
        let workspace = call.scope()?.workspace();
        let sentence = match checked_sentence(&refusal.sentence) {
            Ok(sentence) => sentence,
            Err(problem) => return Ok(Err(problem)),
        };
        let mut kept = self.kept();
        let found = kept.accounts.get_mut(&refusal.account);
        let Some((owner, account)) = found else {
            return Ok(Err(account_not_found()));
        };
        if *owner != workspace {
            return Ok(Err(account_not_found()));
        }
        account.state = AccountState::Refused;
        account.refusal = Some(sentence);
        Ok(Ok(account.clone()))
    }
}
