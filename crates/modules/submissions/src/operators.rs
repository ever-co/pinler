// SPDX-License-Identifier: Apache-2.0
//! The operators behind the destinations. One operator often runs many sites on one template, and a listing on each of
//! them says the same thing many times. A product is offered at most two sites of one operator, and a campaign never
//! goes to more.

use std::collections::{HashMap, HashSet};

use ever_pinler_destination_api::Playbook;

/// The sites that count for a product, by their operator. A destination whose playbook names no operator never counts.
#[derive(Debug, Default)]
pub(crate) struct Operators<'a> {
    counted: HashMap<&'a str, Vec<&'a Playbook>>,
}

/// The sites that hold the places of an operator, so another of its sites is not offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Taken<'a>(&'a str, &'a str);

impl Taken<'_> {
    /// Why the ranking puts a site behind the others.
    pub(crate) fn reason(&self) -> String {
        let Self(first, second) = self;
        format!(
            "Has the same operator as {first} and {second}. Pinler offers at most two sites of one operator for a product."
        )
    }

    /// Why a campaign does not take a site.
    pub(crate) fn refusal(&self) -> String {
        let Self(first, second) = self;
        format!(
            "This destination has the same operator as {first} and {second}. A submission plan goes to at most two sites of one operator."
        )
    }
}

impl<'a> Operators<'a> {
    /// The operators of the destinations a product is on, or goes to.
    pub(crate) fn of<'b>(
        catalogue: &'a [Playbook],
        used: impl IntoIterator<Item = &'b str>,
    ) -> Self {
        let used: HashSet<&str> = used.into_iter().collect();
        let mut operators = Self::default();
        for playbook in catalogue {
            if used.contains(playbook.id.as_str()) {
                operators.sites(playbook).push(playbook);
            }
        }
        operators
    }

    fn sites(&mut self, playbook: &'a Playbook) -> &mut Vec<&'a Playbook> {
        let operator = playbook.operator.as_ref();
        // A site without a named operator stands for itself.
        let id = operator.map_or(playbook.id.as_str(), |operator| operator.id.as_str());
        self.counted.entry(id).or_default()
    }

    /// Counts one more site for the product, or says which two hold the places of its operator.
    pub(crate) fn admit(&mut self, playbook: &'a Playbook) -> Result<(), Taken<'a>> {
        let sites = self.sites(playbook);
        if let [first, second, ..] = sites.as_slice() {
            return Err(Taken(&first.name, &second.name));
        }
        sites.push(playbook);
        Ok(())
    }
}
