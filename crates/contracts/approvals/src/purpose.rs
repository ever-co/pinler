// SPDX-License-Identifier: Apache-2.0
//! Why something is sent.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a message is for. Its footer, its proof and what blocks it follow from this.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum PurposeKind {
    /// Somebody asked for it by what they did: confirm an address, answer a request.
    Service,
    /// Somebody joined an audience and gets its mail.
    Marketing,
    /// One letter to one person who did not join anything.
    Outreach,
    /// An answer in a conversation.
    Reply,
}

impl PurposeKind {
    /// Whether it is written to one person by name, so that each needs a yes of its own.
    #[must_use]
    pub const fn is_a_letter(self) -> bool {
        matches!(self, Self::Outreach | Self::Reply)
    }
}
