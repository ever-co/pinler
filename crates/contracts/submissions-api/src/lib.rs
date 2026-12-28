// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `submissions`, `submissions.profiles@1`.
//!
//! A person describes a product once, in the product profile of a project, and every entry for a destination is
//! prepared from it. Press releases, mentions and content read the same profile, and the words a page shows when it
//! lists the product, through this contract and never from the tables of the module. The share link and the badge of a
//! product are never part of the profile.
//!
//! With the feature `testing` there is a fake in memory and the suite the fake and the module both pass.

mod profile;
mod terms;
#[cfg(feature = "testing")]
pub mod testing;

pub use profile::{Pricing, ProductKind, ProductProfile, RepositoryFacts};
pub use terms::{ListingTerms, product_addresses};

use ever_pinler_core::contract;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;

/// What a person reads when a project has no profile.
pub const NO_PROFILE: &str = "This project has no product profile yet.";

/// The refusal for a project that does not exist or belongs to another workspace. Nobody learns which.
#[must_use]
pub fn project_not_found() -> Problem {
    Problem::not_found("Project was not found.")
}

/// The refusal of a read for a project without a profile.
#[must_use]
pub fn no_profile() -> Problem {
    Problem::not_found(NO_PROFILE)
}

/// The refusal of the listing terms for a project without a profile: the caller asked about a listing that cannot
/// exist yet.
#[must_use]
pub fn no_profile_for_terms() -> Problem {
    Problem::conflict("no_profile", NO_PROFILE)
}

contract! {
    /// The product profiles of the projects of the workspace a call is for.
    pub trait Submissions = "submissions.profiles" @ 1, Service {
        /// The profile of a project, or nothing when it has none yet; [`project_not_found`] for a project of another
        /// workspace.
        fn find(ProjectId) -> Result<Option<ProductProfile>, Problem> as "find", resend Safe;
        /// The profile of a project, or [`no_profile`]; [`project_not_found`] for a project of another workspace.
        fn read(ProjectId) -> Result<ProductProfile, Problem> as "read", resend Safe;
        /// The words a page shows when it lists the product, or [`no_profile_for_terms`]; [`project_not_found`] for a
        /// project of another workspace.
        fn listing_terms(ProjectId) -> Result<ListingTerms, Problem> as "listing-terms", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn every_question_only_reads() {
        let operations = <dyn Submissions as Contract>::operations();
        let marks: Vec<Resend> = operations.iter().map(|one| one.resend).collect();
        assert_eq!(marks, [Resend::Safe; 3]);
        let name = <dyn Submissions as Contract>::CONTRACT.to_string();
        assert_eq!(name, "submissions.profiles@1");
    }

    #[test]
    fn the_refusals_keep_the_old_sentences() {
        assert_eq!(project_not_found().status, 404);
        assert_eq!(project_not_found().message, "Project was not found.");
        assert_eq!(no_profile().status, 404);
        assert_eq!(no_profile().message, NO_PROFILE);
        assert_eq!(no_profile_for_terms().status, 409);
        assert_eq!(no_profile_for_terms().message, NO_PROFILE);
    }
}
