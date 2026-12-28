// SPDX-License-Identifier: Apache-2.0
//! The suite every provider of [`Secrets`] passes.
//!
//! A provider's test builds a [`Bench`] that makes the provider with the secrets a check names, and [`provider`] runs
//! every promise below on it. The values are made up.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::contract::{Call, Contract};
use ever_pinler_test_utils::{call_in, two_workspaces};

use crate::{SecretName, SecretValue, Secrets};

/// What a suite needs of the provider it tests.
#[async_trait]
pub trait Bench: Send + Sync {
    /// The provider, holding these secrets and no others.
    fn secrets(&self, held: &[(&str, &str)]) -> Arc<dyn Secrets>;
}

const SESSION: &str = "PINLER_SESSION_SECRET";
const MASTER: &str = "PINLER_CREDENTIALS_SECRET";
const KEPT: &str = "ANTHROPIC_API_KEY";

fn call() -> Call {
    let [acme, _] = two_workspaces();
    Call {
        workspace: None,
        ..call_in(&acme)
    }
}

fn name(text: &str) -> SecretName {
    SecretName::new(text).expect("a name")
}

async fn read(secrets: &Arc<dyn Secrets>, wanted: &str) -> Option<SecretValue> {
    let answer = secrets.read(&call(), name(wanted)).await;
    answer.expect("an answer")
}

/// Everything below, one after the other.
pub async fn provider(bench: &impl Bench) {
    reads_what_it_holds(bench).await;
    nothing_for_a_secret_it_lacks(bench).await;
    an_empty_value_is_none(bench).await;
    through_json(bench).await;
}

/// Each secret comes back as it was kept, a name operators know from before included.
pub async fn reads_what_it_holds(bench: &impl Bench) {
    let held = [
        (SESSION, "made-up-session-secret-0001"),
        (MASTER, "m\u{e4}de up with spaces and = signs"),
        (KEPT, "sk-made-up-0002"),
    ];
    let secrets = bench.secrets(&held);
    for (wanted, value) in held {
        let found = read(&secrets, wanted).await.expect("a value");
        assert_eq!(found.reveal(), value, "{wanted}");
    }
}

/// A secret it does not hold is none, and no error.
pub async fn nothing_for_a_secret_it_lacks(bench: &impl Bench) {
    let secrets = bench.secrets(&[(SESSION, "made-up-session-secret-0001")]);
    assert_eq!(read(&secrets, MASTER).await, None);
}

/// An empty value counts as none.
pub async fn an_empty_value_is_none(bench: &impl Bench) {
    let secrets = bench.secrets(&[(SESSION, "")]);
    assert_eq!(read(&secrets, SESSION).await, None);
}

/// Behind its JSON form it answers the same.
pub async fn through_json(bench: &impl Bench) {
    let secrets = bench.secrets(&[(SESSION, "made-up-session-secret-0001")]);
    let endpoint = <dyn Secrets as Contract>::endpoint(secrets);
    let remote = <dyn Secrets as Contract>::remote(endpoint);
    let found = read(&remote, SESSION).await.expect("a value");
    assert_eq!(found.reveal(), "made-up-session-secret-0001");
    assert_eq!(read(&remote, MASTER).await, None);
}
