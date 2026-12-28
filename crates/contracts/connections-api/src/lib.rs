// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the module `connections` about the accounts a workspace connected elsewhere.
//!
//! An account is the workspace's own sign-in or key at an outside service: a Google account, a key of an analytics
//! service. The plugin host keeps the key sealed and opens it only in the plugin that makes a call, so nothing here ever
//! carries a key. A module learns which accounts exist, whether they work, and where a person goes to connect one; a
//! plugin that was refused says so, and the account shows it until a person connects it again.
//!
//! Which model does which kind of work is asked in [`models`].
//!
//! With the feature `testing` there is a fake in memory and the suite that the fake and the module both pass.

pub mod models;
#[cfg(feature = "testing")]
pub mod testing;

use ever_pinler_core::contract;
use ever_pinler_core::name::PluginId;
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use uuid::Uuid;

/// The longest path of the web app a person is sent back to.
pub const LONGEST_PATH: usize = 2_000;

/// The longest sentence of a refusal.
pub const LONGEST_SENTENCE: usize = 500;

/// One account of a workspace.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct AccountId(pub Uuid);

impl std::fmt::Display for AccountId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Whether an account can be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    /// It answered the last time it was used or checked.
    Works,
    /// The service refused it: the sign-in expired, was taken back, or the key is wrong.
    Refused,
    /// Nobody has used or checked it since it was saved.
    Unchecked,
    /// An owner switched it off.
    Off,
}

/// An account as other modules see it: never its key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Account {
    /// Its id.
    pub id: AccountId,
    /// The plugin that uses it.
    pub plugin: PluginId,
    /// What a person recognises it by: the address of the account at the service, or the host of an own instance.
    pub label: String,
    /// Whether it can be used.
    pub state: AccountState,
    /// The sentence of the last refusal, while the account is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refusal: Option<String>,
    /// When a person connected it.
    #[serde(with = "time::serde::rfc3339")]
    #[schemars(with = "String", extend("format" = "date-time"))]
    pub connected_at: OffsetDateTime,
}

/// Which accounts of the workspace of the call.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountQuery {
    /// Only the accounts of this plugin; every account when it is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<PluginId>,
}

/// Where a person goes to connect an account for a plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectLinkAsk {
    /// The plugin that needs the account.
    pub plugin: PluginId,
    /// The page of the web app the person comes back to: a path that starts with one `/`.
    pub back_to: String,
}

/// How a person connects an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConnectKind {
    /// A sign-in at the service, which gives Pinler a grant that can only read.
    SignIn,
    /// The account form of the plugin, where a person pastes a key.
    AccountForm,
}

/// The way to connect an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectLink {
    /// Where the person goes: a path of the web app.
    pub address: String,
    /// What the person finds there.
    pub kind: ConnectKind,
}

/// A plugin was refused by the service with this account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AccountRefused {
    /// The account.
    pub account: AccountId,
    /// What a person reads about it, 1 to [`LONGEST_SENTENCE`] characters.
    pub sentence: String,
}

contract! {
    /// The accounts of the workspace a call is for.
    pub trait Connections = "connections.accounts" @ 1, Service {
        /// The accounts of the workspace, the oldest first, then by id.
        fn accounts(AccountQuery) -> Vec<Account> as "accounts", resend Safe;
        /// Where a person connects an account for the plugin, or why the path to come back to is refused.
        fn connect_link(ConnectLinkAsk) -> Result<ConnectLink, Problem> as "connect-link", resend Safe;
        /// Marks an account of this workspace as refused with the sentence, or [`account_not_found`]. Saying it twice
        /// changes nothing more.
        fn refused(AccountRefused) -> Result<Account, Problem> as "refused", resend Safe;
    }
}

/// The refusal for an account that does not exist or belongs to another workspace. Nobody learns which.
#[must_use]
pub fn account_not_found() -> Problem {
    Problem::not_found("Account was not found.")
}

/// Refuses a path that leads out of the web app. Whoever implements [`Connections`] asks this first.
pub fn check_back_to(path: &str) -> Result<(), Problem> {
    let refused = || Problem::bad_request("Come back to a page of this app.");
    let inside = path.starts_with('/') && !path.starts_with("//") && !path.starts_with("/\\");
    if !inside || path.len() > LONGEST_PATH {
        return Err(refused());
    }
    if path.chars().any(char::is_control) {
        return Err(refused());
    }
    Ok(())
}

/// The sentence of a refusal without the spaces around it, or why it is refused.
pub fn checked_sentence(sentence: &str) -> Result<String, Problem> {
    let sentence = sentence.trim();
    let length = sentence.chars().count();
    if length == 0 || length > LONGEST_SENTENCE {
        let message = format!("Say why in 1 to {LONGEST_SENTENCE} characters.");
        return Err(Problem::bad_request(message));
    }
    Ok(sentence.to_owned())
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::contract::{Contract, Resend};

    use super::*;

    #[test]
    fn every_operation_may_be_asked_again() {
        let operations = <dyn Connections as Contract>::operations();
        let marks: Vec<(&str, Resend)> = operations
            .iter()
            .map(|one| (one.name.as_str(), one.resend))
            .collect();
        let expected = [
            ("accounts", Resend::Safe),
            ("connect-link", Resend::Safe),
            ("refused", Resend::Safe),
        ];
        assert_eq!(marks, expected);
        let name = <dyn Connections as Contract>::CONTRACT.to_string();
        assert_eq!(name, "connections.accounts@1");
    }

    #[test]
    fn a_person_comes_back_only_to_a_page_of_this_app() {
        for good in ["/", "/projects/1/site-data", "/settings?tab=connections"] {
            assert_eq!(check_back_to(good), Ok(()), "{good}");
        }
        let too_long = format!("/{}", "a".repeat(LONGEST_PATH));
        let wrong = [
            "",
            "projects",
            "//evil.test/",
            "/\\evil.test",
            "https://evil.test/",
            "/a\nb",
        ];
        for bad in wrong.iter().copied().chain([too_long.as_str()]) {
            let refused = check_back_to(bad).expect_err("refused");
            assert_eq!(refused.message, "Come back to a page of this app.", "{bad}");
        }
    }

    #[test]
    fn a_refusal_says_why_in_a_sentence() {
        let kept = checked_sentence("  Google refused the sign-in.  ").expect("kept");
        assert_eq!(kept, "Google refused the sign-in.");
        let too_long = "a".repeat(LONGEST_SENTENCE + 1);
        for bad in ["", "   ", too_long.as_str()] {
            let refused = checked_sentence(bad).expect_err("refused");
            assert_eq!(refused.message, "Say why in 1 to 500 characters.");
        }
    }

    #[test]
    fn an_account_keeps_its_shape_in_json() {
        let account = Account {
            id: AccountId(Uuid::nil()),
            plugin: PluginId::from_static("ever.site-source.fake"),
            label: "owner@example.com".into(),
            state: AccountState::Refused,
            refusal: Some("The key was refused.".into()),
            connected_at: OffsetDateTime::UNIX_EPOCH,
        };
        let json = serde_json::to_value(&account).expect("json");
        let expected = serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000000",
            "plugin": "ever.site-source.fake",
            "label": "owner@example.com",
            "state": "refused",
            "refusal": "The key was refused.",
            "connected_at": "1970-01-01T00:00:00Z",
        });
        assert_eq!(json, expected);
    }
}
