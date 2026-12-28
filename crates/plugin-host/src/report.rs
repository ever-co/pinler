// SPDX-License-Identifier: Apache-2.0
//! Works out what fills each contract of an installation.

use std::collections::BTreeMap;

use ever_pinler_core::contract::{ContractRef, SeamKind};
use ever_pinler_core::name::PartId;
use ever_pinler_module_api::{Filling, FillingState, Report, SeamReport};

use crate::installation::{Installation, InstalledPlugin};

/// The report of an installation. `why_idle` gives the reason when a plugin does nothing for a contract.
pub(crate) fn report_of(
    installation: &Installation,
    why_idle: impl Fn(&InstalledPlugin, &ContractRef, SeamKind) -> Option<String>,
) -> Report {
    let mut seams: BTreeMap<&ContractRef, SeamReport> = BTreeMap::new();
    let mut add = |contract, kind, part: &PartId, state| {
        let is_chosen = kind == SeamKind::Provider;
        let seam = seams.entry(contract).or_insert_with(|| SeamReport {
            contract: contract.clone(),
            kind,
            variable: is_chosen.then(|| contract.provider_variable()),
            parts: Vec::new(),
        });
        let part = part.clone();
        seam.parts.push(Filling { part, state });
    };
    for module in installation.modules() {
        for provided in &module.manifest.provides {
            let state = FillingState::Works;
            let part = &module.manifest.id;
            add(&provided.contract, provided.seam, part, state);
        }
    }
    for plugin in installation.plugins() {
        for provided in &plugin.manifest.provides {
            let (contract, kind) = (&provided.contract, provided.seam);
            let state = match why_idle(plugin, contract, kind) {
                Some(why) => FillingState::Idle(why),
                None if kind == SeamKind::Connection => FillingState::ForAccounts {
                    operators_account: plugin.account_of_operator().is_some(),
                },
                None if !plugin.is_shared(kind) => FillingState::ForSettings,
                None => FillingState::Works,
            };
            add(contract, kind, plugin.id(), state);
        }
    }
    let modules = installation.modules().iter();
    let left_out = installation.left_out().iter();
    Report {
        modules: modules.map(|module| module.manifest.id.clone()).collect(),
        left_out: left_out.map(|manifest| manifest.id.clone()).collect(),
        seams: seams.into_values().collect(),
        refused: refused_wishes(installation),
    }
}

fn refused_wishes(installation: &Installation) -> BTreeMap<PartId, Vec<String>> {
    let plugins = installation.plugins().iter();
    let refused = plugins.filter(|plugin| !plugin.refused.is_empty());
    refused
        .map(|plugin| {
            let names = plugin.refused.iter().map(|wish| wish.name().to_owned());
            (plugin.id().clone(), names.collect())
        })
        .collect()
}
