// SPDX-License-Identifier: Apache-2.0
//! The GitHub account that sends the approved entries of a workspace. It is the account of the source-control plugin:
//! the token is sealed with the other accounts of the workspace and never leaves the server, and the login GitHub
//! names for it is kept beside it, where it is shown.

use ever_pinler_core::problem::Problem;
use ever_pinler_module_api::AccountView;
use ever_pinler_source_control_api::Identity;
use time::OffsetDateTime;

/// The field of the account that holds the token.
pub(crate) const TOKEN: &str = "token";
/// The field of the account that holds the login GitHub named for the token. It is no secret.
pub(crate) const LOGIN: &str = "login";

const FINE_GRAINED: &str = "A fine-grained token cannot open pull requests on lists you do not belong to. Create a classic token with the public_repo scope.";
const NOT_CLASSIC: &str = "Paste a classic GitHub token with the public_repo scope.";
const CANNOT_SEND: &str = "This token cannot open pull requests. Give it the public_repo scope.";
/// The scopes that let a token open pull requests on lists of others.
const SENDING_SCOPES: [&str; 2] = ["public_repo", "repo"];
/// The prefixes of a classic token: one a person makes, and one an application gets.
const CLASSIC_PREFIXES: [&str; 2] = ["ghp_", "gho_"];

/// The connection a person sees. Nothing is connected without a token.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Connection {
    /// The account GitHub named.
    pub(crate) login: Option<String>,
    /// When it was connected.
    pub(crate) connected_at: Option<OffsetDateTime>,
}

impl Connection {
    /// The connection an account holds.
    pub(crate) fn of(account: Option<&AccountView>) -> Option<Self> {
        let account = account?;
        let has_token = account.filled.iter().any(|field| field == TOKEN);
        if !has_token {
            return None;
        }
        Some(Self {
            login: account.shown.get(LOGIN).cloned(),
            connected_at: Some(account.saved_at),
        })
    }
}

/// Refuses what cannot be a classic GitHub token, so GitHub is never asked about it.
pub(crate) fn checked_token(token: &str) -> Result<(), Problem> {
    if token.starts_with("github_pat_") {
        return Err(Problem::bad_request(FINE_GRAINED));
    }
    if !is_classic(token) {
        return Err(Problem::bad_request(NOT_CLASSIC));
    }
    Ok(())
}

/// A prefix of a classic token, then 20 to 250 letters, digits or underscores.
fn is_classic(token: &str) -> bool {
    let mut prefixes = CLASSIC_PREFIXES.iter();
    let rest = prefixes.find_map(|prefix| token.strip_prefix(prefix));
    let Some(rest) = rest else {
        return false;
    };
    let fits = (20..=250).contains(&rest.len());
    fits && rest
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

/// Refuses an account whose token cannot open pull requests.
pub(crate) fn may_send(identity: &Identity) -> Result<(), Problem> {
    let mut scopes = identity.scopes.iter();
    if scopes.any(|scope| SENDING_SCOPES.contains(&scope.as_str())) {
        return Ok(());
    }
    Err(Problem::bad_request(CANNOT_SEND))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ever_pinler_test_utils::TEST_NOW;

    use super::*;

    fn said(refused: Result<(), Problem>) -> Option<String> {
        refused.err().map(|problem| problem.message)
    }

    #[test]
    fn only_a_classic_token_reaches_github() {
        let made_up = "a".repeat(36);
        for taken in [
            format!("ghp_{made_up}"),
            format!("gho_{made_up}"),
            format!("ghp_{}", "a".repeat(20)),
            format!("ghp_{}", "A_1".repeat(83)),
        ] {
            assert_eq!(said(checked_token(&taken)), None, "{taken}");
        }
        let fine_grained = said(checked_token(&format!("github_pat_{}", "d".repeat(40))));
        assert_eq!(fine_grained.as_deref(), Some(FINE_GRAINED));
        for refused in [
            format!("xyz_{made_up}"),
            format!("ghs_{made_up}"),
            format!("ghp_{}", "a".repeat(19)),
            format!("ghp_{}", "a".repeat(251)),
            format!("ghp_{}-", "a".repeat(30)),
            "not a token at all".to_owned(),
        ] {
            assert_eq!(
                said(checked_token(&refused)).as_deref(),
                Some(NOT_CLASSIC),
                "{refused}"
            );
        }
    }

    #[test]
    fn a_token_sends_with_public_repo_or_repo() {
        let identity = |scopes: &[&str]| Identity {
            login: "maker".to_owned(),
            scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
        };
        assert_eq!(
            said(may_send(&identity(&["public_repo", "read:user"]))),
            None
        );
        assert_eq!(said(may_send(&identity(&["repo"]))), None);
        let refused = said(may_send(&identity(&["read:user"])));
        assert_eq!(refused.as_deref(), Some(CANNOT_SEND));
        assert_eq!(said(may_send(&identity(&[]))).as_deref(), Some(CANNOT_SEND));
    }

    #[test]
    fn a_connection_needs_the_token() {
        let account = |filled: &[&str]| AccountView {
            filled: filled.iter().map(|field| (*field).to_owned()).collect(),
            shown: BTreeMap::from([(LOGIN.to_owned(), "maker".to_owned())]),
            saved_at: TEST_NOW,
        };
        let connected = Connection::of(Some(&account(&[LOGIN, TOKEN])));
        let expected = Connection {
            login: Some("maker".to_owned()),
            connected_at: Some(TEST_NOW),
        };
        assert_eq!(connected, Some(expected));
        assert_eq!(Connection::of(Some(&account(&[LOGIN]))), None);
        assert_eq!(Connection::of(None), None);
    }
}
