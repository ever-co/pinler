// SPDX-License-Identifier: Apache-2.0
//! In which order modules start: each one after the modules it requires.

use std::collections::{BTreeMap, BTreeSet};

use ever_pinler_core::contract::{ContractRef, SeamKind};
use ever_pinler_core::name::PartId;
use ever_pinler_plugin_api::manifest::Manifest;

/// Which module offers a service, by the contract of the service.
pub(crate) fn service_owners<'a>(
    manifests: impl Iterator<Item = &'a Manifest>,
) -> BTreeMap<ContractRef, PartId> {
    let mut owners = BTreeMap::new();
    for manifest in manifests {
        for provided in &manifest.provides {
            if provided.seam == SeamKind::Service {
                owners
                    .entry(provided.contract.clone())
                    .or_insert_with(|| manifest.id.clone());
            }
        }
    }
    owners
}

/// The places of the manifests in the order their modules start. Modules that require nothing of each other keep the
/// order they were given in. An error names the modules that require each other.
pub(crate) fn activation_order(manifests: &[&Manifest]) -> Result<Vec<usize>, Vec<PartId>> {
    let owners = service_owners(manifests.iter().copied());
    let places: BTreeMap<&PartId, usize> = manifests
        .iter()
        .enumerate()
        .map(|(place, manifest)| (&manifest.id, place))
        .collect();
    let needs: Vec<Vec<usize>> = manifests
        .iter()
        .map(|manifest| needed_places(manifest, &owners, &places))
        .collect();

    let mut order = Vec::new();
    let mut started = BTreeSet::new();
    while order.len() < manifests.len() {
        let can_start = |place: &usize| {
            let needed = &needs[*place];
            !started.contains(place) && needed.iter().all(|other| started.contains(other))
        };
        let Some(next) = (0..manifests.len()).find(can_start) else {
            let waiting = (0..manifests.len()).filter(|place| !started.contains(place));
            return Err(waiting.map(|place| manifests[place].id.clone()).collect());
        };
        started.insert(next);
        order.push(next);
    }
    Ok(order)
}

fn needed_places(
    manifest: &Manifest,
    owners: &BTreeMap<ContractRef, PartId>,
    places: &BTreeMap<&PartId, usize>,
) -> Vec<usize> {
    let required = manifest.requires.iter();
    required
        .filter_map(|contract| owners.get(contract))
        .filter(|owner| **owner != manifest.id)
        .filter_map(|owner| places.get(owner).copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::name::ModuleId;
    use ever_pinler_plugin_api::Version;
    use ever_pinler_plugin_api::manifest::Provided;

    use super::*;

    fn contract(name: &str) -> ContractRef {
        name.parse().expect("a contract")
    }

    fn module(id: &'static str, offers: &[&str], requires: &[&str]) -> Manifest {
        let id = ModuleId::from_static(id);
        let mut manifest = Manifest::module(id, "A module", "It.", Version::new(0, 1, 0));
        manifest.provides = offers
            .iter()
            .map(|name| Provided {
                contract: contract(name),
                seam: SeamKind::Service,
                offers: Vec::new(),
                enough: Vec::new(),
            })
            .collect();
        manifest.requires = requires.iter().map(|name| contract(name)).collect();
        manifest
    }

    fn order(manifests: &[&Manifest]) -> Result<Vec<String>, Vec<String>> {
        let names = |ids: Vec<PartId>| ids.iter().map(ToString::to_string).collect();
        activation_order(manifests)
            .map(|places| names(places.iter().map(|at| manifests[*at].id.clone()).collect()))
            .map_err(names)
    }

    #[test]
    fn a_module_starts_after_the_ones_it_requires() {
        let reports = module("reports", &[], &["research@1", "projects@1"]);
        let research = module("research", &["research@1"], &["projects@1"]);
        let alone = module("alone", &[], &[]);
        let projects = module("projects", &["projects@1"], &[]);
        let found = order(&[&reports, &research, &alone, &projects]).expect("an order");
        assert_eq!(found, ["alone", "projects", "research", "reports"]);
    }

    #[test]
    fn modules_that_require_each_other_are_named() {
        let first = module("first", &["first@1"], &["second@1"]);
        let second = module("second", &["second@1"], &["first@1"]);
        let alone = module("alone", &[], &[]);
        let circle = order(&[&first, &alone, &second]).expect_err("a circle");
        assert_eq!(circle, ["first", "second"]);
    }

    #[test]
    fn a_module_may_use_its_own_service() {
        let own = module("own", &["own@1"], &["own@1"]);
        assert_eq!(order(&[&own]).expect("an order"), ["own"]);
    }
}
