// SPDX-License-Identifier: Apache-2.0
//! The ended audits of a project as other modules read them, `audits.history@1`.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
pub use ever_pinler_projects_api::ProjectId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// The most audits one question names.
pub const MOST_AUDITS: usize = 20;

/// Audits of a project, by their ids.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditsAsked {
    /// The project.
    pub project: ProjectId,
    /// The audits, [`MOST_AUDITS`] at most.
    pub audits: Vec<Uuid>,
}

impl AuditsAsked {
    /// Refuses more than [`MOST_AUDITS`] audits. Whoever implements [`AuditHistory`] asks this first.
    pub fn check(&self) -> Answer<()> {
        if self.audits.len() <= MOST_AUDITS {
            return Ok(());
        }
        let log = format!(
            "{} audits are asked, and {MOST_AUDITS} at most are read at once",
            self.audits.len()
        );
        Err(CallError::permanent("out_of_range", log))
    }
}

/// An audit that read every page it could, or the pages it could before a person stopped it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CompletedAudit {
    /// Its id.
    pub id: Uuid,
    /// When it was started.
    #[serde(with = "ever_pinler_core::moment")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub created_at: OffsetDateTime,
    /// A text made of what it covered: where it began, how it found pages, how many it could read. Two audits with the
    /// same text can be compared page by page. A caller compares it and reads nothing out of it.
    pub scope: String,
}

contract! {
    /// The audits of the projects of the workspace a call is for. It only reads, and it answers a job as it answers a
    /// person.
    pub trait AuditHistory = "audits.history" @ 1, Service {
        /// Those of the audits that belong to the project and completed, the oldest first, each once. One that still
        /// runs, one that failed, one of another project and one nobody knows are left out, and so is every audit of a
        /// project of another workspace.
        fn completed(AuditsAsked) -> Vec<CompletedAudit> as "completed", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_names_twenty_audits_at_most() {
        let asked = |count: usize| AuditsAsked {
            project: ProjectId(Uuid::nil()),
            audits: vec![Uuid::nil(); count],
        };
        assert_eq!(asked(0).check(), Ok(()));
        assert_eq!(asked(MOST_AUDITS).check(), Ok(()));
        let refused = asked(MOST_AUDITS + 1).check().expect_err("too many");
        assert_eq!(refused.code, "out_of_range");
    }
}
