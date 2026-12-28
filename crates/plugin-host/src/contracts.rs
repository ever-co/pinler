// SPDX-License-Identifier: Apache-2.0
//! The contracts a plugin uses itself. It gets a contract and never learns which plugin fills it. Only beside the many of
//! one contract stands the id of each plugin, so a result can say which one is missing.

use std::sync::Weak;

use ever_pinler_core::contract::{Answer, AnyContract, CallError, ContractRef, SeamKind};
use ever_pinler_core::name::PartId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_module_api::Unavailable;
use ever_pinler_plugin_api::host::Contracts;

use crate::host::Core;
use crate::records::SavedParts;

/// The contracts one plugin names in its manifest.
pub(crate) struct PluginContracts {
    pub(crate) core: Weak<Core>,
    pub(crate) wanted: Vec<ContractRef>,
    /// The workspace the plugin works for, with what it saved. None: for the whole installation.
    pub(crate) workspace: Option<(Workspace, SavedParts)>,
}

impl Contracts for PluginContracts {
    fn find(&self, contract: &ContractRef) -> Answer<AnyContract> {
        let mut found = self.every(contract)?.into_iter();
        let (_, one) = found.next().ok_or_else(|| {
            let log = format!("nothing here offers {contract}");
            CallError::halt("not_offered", log)
        })?;
        if found.next().is_some() {
            let log = format!("{contract} is filled by several plugins; ask for all of them");
            return Err(CallError::halt("several_offered", log));
        }
        one
    }

    fn every(&self, contract: &ContractRef) -> Answer<Vec<(PartId, Answer<AnyContract>)>> {
        if !self.wanted.contains(contract) {
            let log = format!("the manifest does not say that it uses {contract}");
            return Err(CallError::halt("not_granted", log));
        }
        let Some(core) = self.core.upgrade() else {
            return Err(CallError::retry("stopping", "the server stops"));
        };
        let mut found = self.shared(&core, contract);
        found.extend(self.built_for_each_use(&core, contract));
        found.sort_by(|(a, _), (b, _)| a.cmp(b));
        Ok(found)
    }
}

impl PluginContracts {
    fn shared(&self, core: &Core, contract: &ContractRef) -> Vec<(PartId, Answer<AnyContract>)> {
        let is_for_plugins = |seam| matches!(seam, SeamKind::Provider | SeamKind::Contribution);
        let is_on = |part: &PartId| {
            let Some((_, saved)) = &self.workspace else {
                return true;
            };
            let manifest = core.installation.manifest(part);
            manifest.is_some_and(|manifest| core.is_on_with(manifest, saved))
        };
        let offered = core.offered().iter();
        offered
            .filter(|one| one.built.contract() == contract && is_for_plugins(one.seam))
            .filter(|one| is_on(&one.part))
            .map(|one| (one.part.clone(), Ok(one.built.clone())))
            .collect()
    }

    fn built_for_each_use(
        &self,
        core: &Core,
        contract: &ContractRef,
    ) -> Vec<(PartId, Answer<AnyContract>)> {
        let filling = core.built_for_each_use(contract);
        let contributions = filling.filter(|(_, one)| one.seam == SeamKind::Contribution);
        let found = contributions.filter_map(|(plugin, registration)| {
            let id = plugin.id();
            let Some((workspace, saved)) = &self.workspace else {
                let log =
                    format!("{id} works with the settings of a workspace, and this call has none");
                return Some((id.clone(), Err(CallError::halt("needs_workspace", log))));
            };
            let built = match core.connect(plugin, registration, workspace, saved) {
                Ok(built) => Ok(built),
                Err(Unavailable::SwitchedOff | Unavailable::NotConnected) => return None,
                Err(why) => Err(CallError::halt("not_built", format!("{id}: {why}"))),
            };
            Some((id.clone(), built))
        });
        found.collect()
    }
}
