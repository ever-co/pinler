// SPDX-License-Identifier: Apache-2.0
//! What stands where a test gives nothing: every call is refused.

use std::collections::BTreeMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::name::PartId;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_core::secret::Secret;
use ever_pinler_db::TenantTxn;
use ever_pinler_plugin_api::outbound::{HttpRequest, HttpStream, Outbound, OutboundError, Reason};
use ever_pinler_vault::{Sealed, SealedFor, Vault, VaultError};
use serde_json::{Map, Value};

use crate::directory::Unavailable;
use crate::parts::{PartRefusal, PartView, Parts};

pub(super) struct Nowhere;

impl Vault for Nowhere {
    fn seal(&self, _: &SealedFor, _: &Secret) -> Result<Sealed, VaultError> {
        Err(VaultError::NoKey)
    }

    fn open(&self, _: &SealedFor, _: &Sealed) -> Result<Secret, VaultError> {
        Err(VaultError::NoKey)
    }
}

#[async_trait]
impl Outbound for Nowhere {
    async fn open(&self, _: HttpRequest) -> Result<HttpStream, OutboundError> {
        Err(OutboundError::new(
            Reason::HostNotGranted,
            "no calls in this test",
        ))
    }

    async fn text_records(&self, _: &str) -> Result<Vec<String>, OutboundError> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl Parts for Nowhere {
    async fn list(&self, _: &TenantScope) -> Result<Vec<PartView>, Unavailable> {
        Ok(Vec::new())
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
