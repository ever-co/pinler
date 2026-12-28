// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `mentions`, `mentions.sender@1`.
//!
//! A person says once, in the settings of the pitches of a project, under which name they write to other sites. A press
//! release starts with the same name as its contact. The company, the postal address and the opt-out line beside the name
//! belong to pitches and stay in the module.
//!
//! With the feature `testing` there is a fake in memory and the suite the fake and the module both pass.

#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_projects_api::ProjectId;

contract! {
    /// Who writes for the projects of the workspace a call is for.
    pub trait Mentions = "mentions.sender" @ 1, Service {
        /// The name under which the pitches of a project are sent. Nothing while none is saved, and nothing for a project
        /// of another workspace.
        fn sender_name(ProjectId) -> Option<String> as "sender-name", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn the_question_only_reads() {
        let operations = <dyn Mentions as Contract>::operations();
        let marks: Vec<Resend> = operations.iter().map(|one| one.resend).collect();
        assert_eq!(marks, [Resend::Safe]);
        let name = <dyn Mentions as Contract>::CONTRACT.to_string();
        assert_eq!(name, "mentions.sender@1");
    }
}
