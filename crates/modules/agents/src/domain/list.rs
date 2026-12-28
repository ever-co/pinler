// SPDX-License-Identifier: Apache-2.0
//! What an assistant may look at and do.

use std::collections::BTreeMap;

use ever_pinler_agents_api::AbilityDecl;
use ever_pinler_core::name::DeclName;

/// The abilities the parts of this installation declare, and which of them stand on the list of one assistant.
#[derive(Debug, Clone, Default)]
pub struct Abilities {
    known: BTreeMap<DeclName, AbilityDecl>,
    listed: BTreeMap<DeclName, Vec<String>>,
}

impl Abilities {
    /// All that this installation has, with an empty list.
    pub fn of(known: impl IntoIterator<Item = AbilityDecl>) -> Self {
        let known = known.into_iter().map(|one| (one.name.clone(), one));
        Self {
            known: known.collect(),
            listed: BTreeMap::new(),
        }
    }

    /// Puts one on the list, narrowed to these choices. With none it is not narrowed. One that this installation does not
    /// have stands on the list and does nothing.
    #[must_use]
    pub fn with(mut self, name: DeclName, chosen: Vec<String>) -> Self {
        self.listed.insert(name, chosen);
        self
    }

    /// The ability, when this installation has it.
    #[must_use]
    pub fn known(&self, name: &DeclName) -> Option<&AbilityDecl> {
        self.known.get(name)
    }

    /// The ability, when it stands on the list and this installation has it.
    #[must_use]
    pub fn listed(&self, name: &DeclName) -> Option<&AbilityDecl> {
        self.listed.get(name)?;
        self.known.get(name)
    }

    /// What a person narrowed it to, or nothing when it is not narrowed.
    #[must_use]
    pub fn chosen(&self, name: &DeclName) -> &[String] {
        self.listed.get(name).map_or(&[], Vec::as_slice)
    }
}
