// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn accounts_stay_in_their_workspace() {
//!     conformance::listing(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any account.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::PluginId;
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{
    AccountId, AccountQuery, AccountRefused, AccountState, ConnectKind, ConnectLinkAsk, Connections,
};

/// A plugin that reads search data, with a sign-in at its service.
pub const SIGNS_IN: PluginId = PluginId::from_static("ever.site-source.made-up-search");

/// A plugin that reads visits, with a key pasted into its account form.
pub const TAKES_A_KEY: PluginId = PluginId::from_static("ever.site-source.made-up-visits");

/// What a suite needs of the thing it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The service under test.
    fn connections(&self) -> Arc<dyn Connections>;

    /// Connects an account that works, a minute after the one before.
    async fn add_account(&self, workspace: WorkspaceId, plugin: PluginId, label: &str)
    -> AccountId;

    /// Accounts of this plugin are connected with a sign-in at its service.
    async fn signs_in(&self, plugin: PluginId);
}

/// Each workspace lists its own accounts, the oldest first, all of them or those of one plugin.
pub async fn listing(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let first = bench
        .add_account(acme.id, SIGNS_IN, "one@example.com")
        .await;
    let theirs = bench
        .add_account(birch.id, SIGNS_IN, "birch@example.com")
        .await;
    let second = bench
        .add_account(acme.id, TAKES_A_KEY, "stats.example.com")
        .await;
    let third = bench
        .add_account(acme.id, SIGNS_IN, "two@example.com")
        .await;
    let connections = bench.connections();
    let (in_acme, in_birch) = (call_in(&acme), call_in(&birch));

    let every = connections.accounts(&in_acme, AccountQuery::default());
    let every = every.await.expect("an answer");
    let ids: Vec<AccountId> = every.iter().map(|account| account.id).collect();
    assert_eq!(
        ids,
        [first, second, third],
        "oldest first, none of another workspace"
    );
    assert!(
        every
            .iter()
            .all(|account| account.state == AccountState::Works)
    );
    assert!(every.iter().all(|account| account.refusal.is_none()));
    assert_eq!(every[1].label, "stats.example.com");

    let one_plugin = AccountQuery {
        plugin: Some(SIGNS_IN),
    };
    let searched = connections.accounts(&in_acme, one_plugin.clone());
    let searched = searched.await.expect("an answer");
    let ids: Vec<AccountId> = searched.iter().map(|account| account.id).collect();
    assert_eq!(ids, [first, third]);

    let other = connections.accounts(&in_birch, one_plugin);
    let other = other.await.expect("an answer");
    let ids: Vec<AccountId> = other.iter().map(|account| account.id).collect();
    assert_eq!(ids, [theirs]);
}

/// A refusal marks an account of the workspace and keeps its sentence; another workspace's account is not found.
pub async fn refusing(bench: &impl Bench) {
    let [acme, birch] = two_workspaces();
    let account = bench
        .add_account(acme.id, SIGNS_IN, "one@example.com")
        .await;
    let connections = bench.connections();
    let (in_acme, in_birch) = (call_in(&acme), call_in(&birch));
    let refusal = AccountRefused {
        account,
        sentence: " Google refused the saved sign-in. ".into(),
    };

    let from_birch = connections.refused(&in_birch, refusal.clone());
    let from_birch = from_birch.await.expect("an answer");
    let problem = from_birch.expect_err("not their account");
    assert_eq!(
        (problem.status, problem.message.as_str()),
        (404, "Account was not found.")
    );

    let marked = connections.refused(&in_acme, refusal.clone());
    let marked = marked.await.expect("an answer").expect("marked");
    assert_eq!(marked.state, AccountState::Refused);
    assert_eq!(
        marked.refusal.as_deref(),
        Some("Google refused the saved sign-in.")
    );
    let again = connections.refused(&in_acme, refusal);
    let again = again.await.expect("an answer").expect("marked again");
    assert_eq!(again, marked, "saying it twice changes nothing more");

    let listed = connections.accounts(&in_acme, AccountQuery::default());
    let listed = listed.await.expect("an answer");
    assert_eq!(listed, [marked]);

    let empty = AccountRefused {
        account,
        sentence: "  ".into(),
    };
    let refused = connections.refused(&in_acme, empty);
    let refused = refused.await.expect("an answer").expect_err("no sentence");
    assert_eq!(refused.status, 400);
}

/// A person is sent to a sign-in or to the account form, and comes back only to a page of this app.
pub async fn linking(bench: &impl Bench) {
    let [acme, _] = two_workspaces();
    bench.signs_in(SIGNS_IN).await;
    let connections = bench.connections();
    let in_acme = call_in(&acme);
    let ask = |plugin: PluginId, back_to: &str| ConnectLinkAsk {
        plugin,
        back_to: back_to.to_owned(),
    };

    let back = "/projects/1/site-data";
    let sign_in = connections.connect_link(&in_acme, ask(SIGNS_IN, back));
    let sign_in = sign_in.await.expect("an answer").expect("a link");
    assert_eq!(sign_in.kind, ConnectKind::SignIn);
    assert!(sign_in.address.starts_with('/'), "{}", sign_in.address);

    let form = connections.connect_link(&in_acme, ask(TAKES_A_KEY, back));
    let form = form.await.expect("an answer").expect("a link");
    assert_eq!(form.kind, ConnectKind::AccountForm);
    assert!(form.address.starts_with('/'), "{}", form.address);

    let away = connections.connect_link(&in_acme, ask(SIGNS_IN, "https://evil.test/"));
    let away = away.await.expect("an answer").expect_err("refused");
    assert_eq!(away.message, "Come back to a page of this app.");
}
