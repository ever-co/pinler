// SPDX-License-Identifier: Apache-2.0
//! The parts of every workspace: the made-up supplier alone, on and configured until a test says otherwise. It is kept
//! under the part the test host offers its services as, so the plugin the host builds is this one.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_module_api::{PartRefusal, PartView, Parts, Unavailable};
use ever_pinler_plugin_api::manifest::Manifest;
use serde_json::{Map, Value};

use super::supplier::MadeUpSerp;

/// The part the test host offers its services as.
const OFFERED: PartId = PartId::from_static("offered-by-the-test");

/// The one supplier, as every workspace sees it, and those a test adds beside it.
pub(crate) struct OneSupplier {
    first: Mutex<PartView>,
    others: Mutex<Vec<PartView>>,
}

fn view_of(manifest: Manifest, configured: bool) -> PartView {
    PartView {
        manifest: Arc::new(manifest),
        on: true,
        lock: None,
        configured,
        settings: Map::new(),
        takes_account: false,
        account: None,
        more_accounts: Vec::new(),
        lacks: None,
        uses_operators_account: false,
    }
}

impl OneSupplier {
    pub(crate) fn new() -> Self {
        Self::of(MadeUpSerp::manifest())
    }

    /// The supplier of this manifest.
    pub(crate) fn of(mut manifest: Manifest) -> Self {
        manifest.id = OFFERED;
        Self {
            first: Mutex::new(view_of(manifest, true)),
            others: Mutex::default(),
        }
    }

    /// Lists another supplier beside it. Nothing answers for that one.
    pub(crate) fn add(&self, manifest: Manifest, configured: bool) {
        let mut others = self.others.lock().unwrap_or_else(PoisonError::into_inner);
        others.push(view_of(manifest, configured));
    }

    fn first(&self) -> MutexGuard<'_, PartView> {
        self.first.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// From now on it is switched off, or not.
    pub(crate) fn switch(&self, on: bool) {
        self.first().on = on;
    }

    /// From now on it has its account, or not.
    pub(crate) fn configure(&self, configured: bool) {
        self.first().configured = configured;
    }
}

#[async_trait]
impl Parts for OneSupplier {
    async fn list(&self, _: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        let others = self.others.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = vec![self.first().clone()];
        all.extend(others.iter().cloned());
        Ok(all)
    }

    async fn switch(&self, _: &TenantTxn, _: &PartId, _: bool) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn set(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: Map<String, Value>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn save_account(
        &self,
        _: &TenantTxn,
        _: &PartId,
        _: BTreeMap<String, Option<Secret>>,
    ) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }

    async fn remove_account(&self, _: &TenantTxn, _: &PartId) -> Result<(), PartRefusal> {
        Err(PartRefusal::Unknown)
    }
}
