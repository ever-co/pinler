// SPDX-License-Identifier: Apache-2.0
//! A name for a workspace that does not tell its real one.

use std::fmt::Write as _;

use ever_pinler_core::name::WorkspaceName;
use sha2::{Digest as _, Sha256};

/// A browser keeps its model settings under this name. Whoever signed in before finds theirs again, so the text in front
/// never changes.
pub(crate) fn workspace_reference(name: &WorkspaceName) -> String {
    let digest = Sha256::new()
        .chain_update("pinler:chat-workspace:v1\0")
        .chain_update(name.as_str())
        .finalize();
    digest.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The value the old server gives for this name.
    #[test]
    fn a_workspace_keeps_the_name_browsers_know() {
        let name = WorkspaceName::parse("acme").expect("a name");
        assert_eq!(
            workspace_reference(&name),
            "889d4c21e463f1b53d505277d817379e427294a9ddbfd22c240c354f6d2838c9"
        );
    }
}
