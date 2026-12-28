// SPDX-License-Identifier: Apache-2.0
//! Other modules and the list of workspaces, as the module of a test sees them.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ever_pinler_core::async_trait;
use ever_pinler_core::clock::{Clock as _, FixedClock};
use ever_pinler_core::contract::{AnyContract, ContractRef};
use ever_pinler_core::id::{SystemIds, WorkspaceId};
use ever_pinler_core::name::{PartId, WorkspaceName};
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::{Db, DbErr, Txn, workspaces};
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::plugin::Verified;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::locked;
use crate::directory::{Directory, Found, PartState, Unavailable};
use crate::others::Neighbour;
use crate::workspaces::{WorkspaceOrder, Workspaces};

/// The part every offered service belongs to.
const OFFERING: PartId = PartId::from_static("offered-by-the-test");

/// What the check of the account of each plugin finds.
pub(super) type Checks = Mutex<BTreeMap<PartId, Result<Verified, Unavailable>>>;

/// What the test offers, switched on for every workspace, and what every workspace switched off.
pub(super) struct Services {
    offered: Vec<AnyContract>,
    switched_off: Vec<ContractRef>,
    offered_as: Vec<(Uuid, AnyContract)>,
    plugins: Vec<OfferedPlugin>,
    checks: Arc<Checks>,
    beside: Vec<Neighbour>,
}

/// A plugin a test offers, with what its manifest says and whether the workspaces switched it on.
#[derive(Clone)]
pub(super) struct OfferedPlugin {
    pub(super) manifest: Arc<Manifest>,
    pub(super) on: Arc<AtomicBool>,
    pub(super) contract: AnyContract,
}

impl OfferedPlugin {
    fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }
}

impl Services {
    pub(super) const fn new(
        offered: Vec<AnyContract>,
        switched_off: Vec<ContractRef>,
        offered_as: Vec<(Uuid, AnyContract)>,
        plugins: Vec<OfferedPlugin>,
        checks: Arc<Checks>,
        beside: Vec<Neighbour>,
    ) -> Self {
        Self {
            offered,
            switched_off,
            offered_as,
            plugins,
            checks,
            beside,
        }
    }

    fn plugins_of<'a>(
        &'a self,
        contract: &'a ContractRef,
    ) -> impl Iterator<Item = &'a OfferedPlugin> {
        self.plugins
            .iter()
            .filter(move |one| one.contract.contract() == contract)
    }

    fn of<'a>(&'a self, contract: &'a ContractRef) -> impl Iterator<Item = &'a AnyContract> {
        self.offered
            .iter()
            .filter(move |one| one.contract() == contract)
    }

    /// Everything the test offers for a contract, whatever is switched on.
    fn all(&self, contract: &ContractRef) -> Vec<Found> {
        let found = self.of(contract).map(|one| Found {
            part: OFFERING,
            built: Ok(one.clone()),
        });
        let plugins = self.plugins_of(contract).map(|plugin| Found {
            part: plugin.manifest.id.clone(),
            built: Ok(plugin.contract.clone()),
        });
        found.chain(plugins).collect()
    }
}

#[async_trait]
impl Directory for Services {
    async fn neighbours(&self, _: &TenantScope) -> Result<Vec<Neighbour>, Unavailable> {
        Ok(self.beside.clone())
    }

    async fn everyone(&self) -> Result<Vec<Neighbour>, Unavailable> {
        Ok(self.beside.clone())
    }

    async fn one(
        &self,
        contract: &ContractRef,
        _: Option<&TenantScope>,
    ) -> Result<AnyContract, Unavailable> {
        if self.switched_off.contains(contract) {
            return Err(Unavailable::SwitchedOff);
        }
        let found = self.of(contract).next().cloned();
        found.ok_or(Unavailable::NotInstalled)
    }

    async fn every(
        &self,
        contract: &ContractRef,
        _: &TenantScope,
    ) -> Result<Vec<Found>, Unavailable> {
        let found = self.of(contract).map(|one| Found {
            part: OFFERING,
            built: Ok(one.clone()),
        });
        let plugins = self.plugins_of(contract).filter(|plugin| plugin.is_on());
        let plugins = plugins.map(|plugin| Found {
            part: plugin.manifest.id.clone(),
            built: Ok(plugin.contract.clone()),
        });
        Ok(found.chain(plugins).collect())
    }

    async fn installed(&self, contract: &ContractRef) -> Result<Vec<Found>, Unavailable> {
        Ok(self.all(contract))
    }

    /// What a test offers counts as set up by the operator too.
    async fn of_the_operator(&self, contract: &ContractRef) -> Result<Vec<Found>, Unavailable> {
        Ok(self.all(contract))
    }

    async fn without_account(
        &self,
        contract: &ContractRef,
        _: &PartId,
    ) -> Result<AnyContract, Unavailable> {
        let found = self.of(contract).next().cloned();
        found.ok_or(Unavailable::NotInstalled)
    }

    async fn connected(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        _: &PartId,
    ) -> Result<AnyContract, Unavailable> {
        self.one(contract, Some(scope)).await
    }

    async fn connected_with(
        &self,
        contract: &ContractRef,
        scope: &TenantScope,
        _: &PartId,
        _: BTreeMap<String, Option<Secret>>,
    ) -> Result<AnyContract, Unavailable> {
        self.one(contract, Some(scope)).await
    }

    async fn connected_as(
        &self,
        contract: &ContractRef,
        _: &TenantScope,
        _: &PartId,
        account: Uuid,
    ) -> Result<AnyContract, Unavailable> {
        let mut offered = self.offered_as.iter();
        let found = offered.find(|(id, one)| *id == account && one.contract() == contract);
        found
            .map(|(_, one)| one.clone())
            .ok_or(Unavailable::NotConnected)
    }

    async fn states(
        &self,
        contract: &ContractRef,
        _: &TenantScope,
    ) -> Result<Vec<PartState>, Unavailable> {
        let states = self.plugins_of(contract).map(|plugin| PartState {
            manifest: Arc::clone(&plugin.manifest),
            on: plugin.is_on(),
            configured: true,
            more_accounts: Vec::new(),
        });
        Ok(states.collect())
    }

    async fn settings(
        &self,
        _: &PartId,
        _: &TenantScope,
    ) -> Result<Map<String, Value>, Unavailable> {
        Ok(Map::new())
    }

    async fn verify(&self, part: &PartId, _: &TenantScope) -> Result<Verified, Unavailable> {
        let checks = locked(&self.checks);
        let found = checks.get(part).cloned();
        found.unwrap_or(Ok(Verified::NotSupported))
    }
}

/// The list of workspaces in the database of the test. Orders that take longer are only written down.
pub(super) struct WorkspaceTable {
    db: Db,
    clock: Arc<FixedClock>,
    orders: Mutex<Vec<WorkspaceOrder>>,
}

impl WorkspaceTable {
    pub(super) const fn new(db: Db, clock: Arc<FixedClock>) -> Self {
        Self {
            db,
            clock,
            orders: Mutex::new(Vec::new()),
        }
    }

    pub(super) fn orders(&self) -> Vec<WorkspaceOrder> {
        locked(&self.orders).clone()
    }
}

#[async_trait]
impl Workspaces for WorkspaceTable {
    async fn named(&self, name: &WorkspaceName) -> Result<Option<Workspace>, DbErr> {
        workspaces::by_name(&self.db.plain_txn().await?, name).await
    }

    async fn get(&self, id: WorkspaceId) -> Result<Option<Workspace>, DbErr> {
        workspaces::by_id(&self.db.plain_txn().await?, id).await
    }

    async fn ensure(&self, name: &WorkspaceName, kind: WorkspaceKind) -> Result<Workspace, DbErr> {
        if let Some(found) = self.named(name).await? {
            return Ok(found);
        }
        let workspace = Workspace {
            id: WorkspaceId::new(&SystemIds),
            name: name.clone(),
            kind,
        };
        let txn = self.db.plain_txn().await?;
        workspaces::add(&txn, &workspace, self.clock.now()).await?;
        txn.commit().await?;
        Ok(workspace)
    }

    async fn order(&self, txn: &Txn, order: WorkspaceOrder) -> Result<(), DbErr> {
        if let WorkspaceOrder::Ensure(workspace) = &order {
            workspaces::add(txn, workspace, self.clock.now()).await?;
            return Ok(());
        }
        locked(&self.orders).push(order);
        Ok(())
    }
}
