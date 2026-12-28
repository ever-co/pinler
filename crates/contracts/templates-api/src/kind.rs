// SPDX-License-Identifier: Apache-2.0
//! What a template is for.

use ever_pinler_approvals_api::PurposeKind;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The kind of a template. It says what its messages are for, and with that the footer, which is part of what a person
/// says yes to.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "kebab-case")]
pub enum TemplateKind {
    /// Asks somebody to confirm that they signed up.
    Confirmation,
    /// Greets somebody who joined.
    Welcome,
    /// One e-mail to many.
    EMail,
    /// One step of a series.
    Step,
    /// A letter to one person who did not join anything.
    Letter,
}

impl TemplateKind {
    /// What a message of this kind is sent for. It never changes, so a version knows its footer when it is saved.
    #[must_use]
    pub const fn purpose(self) -> PurposeKind {
        match self {
            Self::Confirmation => PurposeKind::Service,
            Self::Welcome | Self::EMail | Self::Step => PurposeKind::Marketing,
            Self::Letter => PurposeKind::Outreach,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_has_one_purpose() {
        let table = [
            (
                TemplateKind::Confirmation,
                "confirmation",
                PurposeKind::Service,
            ),
            (TemplateKind::Welcome, "welcome", PurposeKind::Marketing),
            (TemplateKind::EMail, "e-mail", PurposeKind::Marketing),
            (TemplateKind::Step, "step", PurposeKind::Marketing),
            (TemplateKind::Letter, "letter", PurposeKind::Outreach),
        ];
        for (kind, written, purpose) in table {
            assert_eq!(serde_json::to_value(kind).expect("JSON"), written);
            assert_eq!(kind.purpose(), purpose, "{written}");
        }
    }
}
