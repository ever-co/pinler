// SPDX-License-Identifier: Apache-2.0
//! What changes at each look.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{Difference, Part};

/// A part that was different at so many looks in a row changes each time.
const EACH_TIME: u8 = 3;

/// Which parts of a page were different at the last looks. It is stored beside the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Looks {
    #[serde(with = "as_list")]
    parts: BTreeMap<Part, u8>,
}

impl Looks {
    /// Takes in what a look found against the one before it. Gives the parts that were different at three looks in a
    /// row, each of them once.
    pub fn look(&mut self, found: &Difference<'_>) -> Vec<Part> {
        let mut noticed = Vec::new();
        let mut parts = BTreeMap::new();
        for part in &found.parts {
            // The first difference already lies between two looks.
            let looks = self
                .parts
                .get(part)
                .map_or(2, |looks| looks.saturating_add(1));
            if looks == EACH_TIME {
                noticed.push(part.clone());
            }
            parts.insert(part.clone(), looks);
        }
        self.parts = parts;
        noticed
    }

    /// The parts that were different at each of the last three looks or more. Leave them out, and what is left is news.
    #[must_use]
    pub fn each_time(&self) -> Vec<Part> {
        let parts = self.parts.iter().filter(|(_, looks)| **looks >= EACH_TIME);
        parts.map(|(part, _)| part.clone()).collect()
    }
}

/// A part is no text, so it cannot be the name of a field.
mod as_list {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize as _, Serializer};

    use crate::Part;

    pub(super) fn serialize<S: Serializer>(
        parts: &BTreeMap<Part, u8>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        parts.iter().collect::<Vec<_>>().serialize(to)
    }

    pub(super) fn deserialize<'a, D: Deserializer<'a>>(
        from: D,
    ) -> Result<BTreeMap<Part, u8>, D::Error> {
        Vec::<(Part, u8)>::deserialize(from).map(|parts| parts.into_iter().collect())
    }
}
