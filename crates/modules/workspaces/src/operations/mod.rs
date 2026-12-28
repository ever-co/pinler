// SPDX-License-Identifier: Apache-2.0
//! The operations: their addresses, who may call them, and the tool agents get of one of them.

mod invitations;
mod keys;
mod people;

use ever_pinler_http::ModuleRouter;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;

/// No cache keeps the answer, not even the one of the browser.
const NEVER_KEPT: &str = "private, no-store";

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .merge(people::router())
        .merge(invitations::router())
        .merge(keys::router())
}

/// Why an operation on people and invitations is no tool, in the words of the old server.
fn chosen_in_a_browser() -> ToolPolicy {
    ToolPolicy::exempt(
        "A signed-in person chooses a workspace, invites people and joins one in the browser. An agent key belongs to one workspace and only reads its members.",
    )
}

#[cfg(test)]
mod tests {
    use ever_pinler_http::{RateClass, each_operation, policy_of};

    use super::router;

    /// The operations that take the token of an invitation link.
    const GUESSED: [&str; 2] = ["previewWorkspaceInvitation", "acceptWorkspaceInvitation"];

    #[test]
    fn the_token_of_an_invitation_takes_the_limit_of_attempts() {
        let (_, document, _) = router().into_parts();
        let slow = each_operation(&document).filter(|(_, _, operation)| {
            let policy = policy_of(operation).expect("a policy");
            policy.rate == RateClass::Attempt
        });
        let mut slow: Vec<String> = slow
            .map(|(_, _, operation)| operation.operation_id.clone().expect("an id"))
            .collect();
        slow.sort();
        let mut wanted = GUESSED.map(str::to_owned).to_vec();
        wanted.sort();
        assert_eq!(slow, wanted);
    }
}
