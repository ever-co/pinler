// SPDX-License-Identifier: Apache-2.0
//! The sentences of the module that more than one place says, as the old app wrote them.

use ever_pinler_core::problem::Problem;

/// A repository that is no repository of GitHub.
pub(crate) const REPOSITORY: &str = "Give the repository as https://github.com/owner/name.";
/// A kind of destination that does not exist.
pub(crate) const UNKNOWN_KIND: &str = "Unknown destination kind.";
/// A search text that is too long.
pub(crate) const LONG_SEARCH: &str = "Search text is limited to 120 characters.";
/// A destination the catalog does not have.
pub(crate) fn no_destination() -> Problem {
    Problem::not_found("Destination was not found.")
}

/// A website that is no `https` address, as the old check said it.
pub(crate) fn website() -> Problem {
    let sentence = "websiteUrl must be a URL address";
    let field = ever_pinler_core::problem::FieldProblem {
        path: "websiteUrl".to_owned(),
        message: sentence.to_owned(),
    };
    Problem::invalid(sentence, vec![field])
}
