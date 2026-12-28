// SPDX-License-Identifier: Apache-2.0
//! `connections.accounts@1`: which accounts a workspace connected, where a person connects one, and the mark a plugin
//! leaves on an account the service refused.

use ever_pinler_connections_api::{
    Account, AccountQuery, AccountRefused, ConnectKind, ConnectLink, ConnectLinkAsk, Connections,
    account_not_found, check_back_to, checked_sentence,
};
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_module_api::{ModuleContext, PartView};

use crate::accounts::{self, is_listed};
use crate::checks::{self, Finding};
use crate::http::providers_page;

/// The service of the module.
pub(crate) struct ConnectionsService(pub(crate) ModuleContext);

fn failed(error: impl std::fmt::Display) -> CallError {
    CallError::retry("not_read", error.to_string())
}

impl ConnectionsService {
    async fn every(&self, scope: &TenantScope) -> Answer<Vec<Account>> {
        let parts: Vec<PartView> = self.0.parts().list(scope).await.map_err(failed)?;
        let txn = self.0.txn(scope).await.map_err(failed)?;
        let checks = checks::all(&txn).await.map_err(failed)?;
        txn.rollback().await.map_err(failed)?;
        Ok(accounts::of_workspace(scope.workspace(), &parts, &checks))
    }
}

#[async_trait]
impl Connections for ConnectionsService {
    async fn accounts(&self, call: &Call, query: AccountQuery) -> Answer<Vec<Account>> {
        let every = self.every(&call.scope()?).await?;
        let wanted = every.into_iter().filter(|account| {
            let plugin = query.plugin.as_ref();
            plugin.is_none_or(|plugin| *plugin == account.plugin)
        });
        Ok(wanted.collect())
    }

    async fn connect_link(
        &self,
        call: &Call,
        ask: ConnectLinkAsk,
    ) -> Answer<Result<ConnectLink, Problem>> {
        if let Err(refused) = check_back_to(&ask.back_to) {
            return Ok(Err(refused));
        }
        let scope = call.scope()?;
        let parts = self.0.parts().list(&scope).await.map_err(failed)?;
        let mut listed = parts.iter().filter(|part| is_listed(part));
        let found = listed.find(|part| part.manifest.id.as_str() == ask.plugin.as_str());
        let Some(part) = found else {
            return Ok(Err(Problem::not_found("Provider was not found.")));
        };
        let address = format!("{}#provider-{}", providers_page(), part.manifest.saved_id());
        Ok(Ok(ConnectLink {
            address,
            kind: ConnectKind::AccountForm,
        }))
    }

    async fn refused(
        &self,
        call: &Call,
        refusal: AccountRefused,
    ) -> Answer<Result<Account, Problem>> {
        let sentence = match checked_sentence(&refusal.sentence) {
            Ok(sentence) => sentence,
            Err(problem) => return Ok(Err(problem)),
        };
        let scope = call.scope()?;
        let every = self.every(&scope).await?;
        let found = every
            .into_iter()
            .find(|account| account.id == refusal.account);
        let Some(account) = found else {
            return Ok(Err(account_not_found()));
        };
        let txn = self.0.txn(&scope).await.map_err(failed)?;
        let plugin = account.plugin.as_str();
        let finding = Finding::Refused(sentence);
        let now = self.0.now();
        checks::record(&txn, account.id.0, plugin, finding, now)
            .await
            .map_err(failed)?;
        txn.commit().await.map_err(failed)?;
        let now = self.every(&scope).await?;
        let marked = now.into_iter().find(|one| one.id == account.id);
        Ok(marked.ok_or_else(account_not_found))
    }
}
