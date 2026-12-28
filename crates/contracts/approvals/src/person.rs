// SPDX-License-Identifier: Apache-2.0
//! Who one approval from before the marks is for.

use ever_pinler_core::id::ContactId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One person by id, in a yes from before the marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct ById {
    contact: ContactId,
}

impl ById {
    /// Whether it is this person.
    #[must_use]
    pub fn is(&self, contact: ContactId) -> bool {
        self.contact == contact
    }
}
