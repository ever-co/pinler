// SPDX-License-Identifier: Apache-2.0
//! The operations: their addresses, and why agents have no tool for them.
//!
//! What stands below `/api/auth/` is checked in the order of that surface: whether an account can be used here at all,
//! where the request comes from, its body, how often it came, the session. Each check has a sentence of its own, so the
//! host is told to check no credential. A handler takes its body as it arrived, also when it keeps to no rule.

mod credentials;
mod doors;
mod providers;

use axum::http::HeaderName;
use axum::http::header::{CACHE_CONTROL, REFERRER_POLICY};
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_http::{ModuleRouter, OperationPolicy, RateClass};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_plugin_api::tool::ToolPolicy;

/// No cache keeps an answer of this surface, and no other site learns an address with a token in it.
const PRIVATE: [(HeaderName, &str); 2] = [
    (CACHE_CONTROL, "no-store"),
    (REFERRER_POLICY, "no-referrer"),
];

pub(crate) fn router() -> ModuleRouter<ModuleContext> {
    ModuleRouter::new()
        .merge(doors::router())
        .merge(providers::router())
        .merge(credentials::router())
}

/// Why an operation for a person in a browser is no tool, in the words of the old server.
const IN_A_BROWSER: &str =
    "A person signs in to the web workspace in a browser. An agent uses a workspace key instead.";

/// The policy of an operation that checks the caller on its own.
fn own_checks(why_no_tool: &str) -> OperationPolicy {
    let access = AccessRule::signed_in()
        .credential(CredentialNeed::None)
        .browser_too();
    OperationPolicy::new(access, ToolPolicy::exempt(why_no_tool))
}

/// The policy of an operation for a person in a browser.
fn in_a_browser() -> OperationPolicy {
    own_checks(IN_A_BROWSER)
}

/// The policy of an operation for a person in a browser that takes something a caller could guess: a password, or the
/// token of a link in a mail. Such a call takes the limit of attempts of its network before anything else.
fn guessed_in_a_browser() -> OperationPolicy {
    in_a_browser().rate(RateClass::Attempt)
}

#[cfg(test)]
mod tests {
    use ever_pinler_http::{RateClass, each_operation, policy_of};

    use super::router;

    /// The operations that take a password or the token of a link.
    const GUESSED: [&str; 5] = [
        "signInPassword",
        "verifyBrowserEmail",
        "consumeBrowserMailLink",
        "openBrowserResetForm",
        "finishBrowserPasswordReset",
    ];

    #[test]
    fn a_password_or_the_token_of_a_link_takes_the_limit_of_attempts() {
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
