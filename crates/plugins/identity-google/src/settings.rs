// SPDX-License-Identifier: Apache-2.0
//! The two settings of Google. Google is there when both are; a missing half leaves it out, as the sign-in settings do.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_oidc::{Client, ClientSettings, SecretIn};
use url::Url;

/// The issuer, which is the same for every installation.
pub const ISSUER: &str = "https://accounts.google.com";
/// The client id of this server at Google.
pub const CLIENT_ID: &str = "PINLER_AUTH_GOOGLE_CLIENT_ID";
/// The client secret.
pub const CLIENT_SECRET: &str = "PINLER_AUTH_GOOGLE_CLIENT_SECRET";

/// The client of Google.
pub(crate) fn client(env: &DeclaredEnv) -> Answer<Client> {
    let client_id = set(env.get(CLIENT_ID)).ok_or_else(|| not_set(CLIENT_ID))?;
    let secret = env.secret(CLIENT_SECRET);
    let client_secret = secret.filter(|secret| !secret.reveal().trim().is_empty());
    let client_secret = client_secret.ok_or_else(|| not_set(CLIENT_SECRET))?;
    let issuer = Url::parse(ISSUER).map_err(|_| not_set(ISSUER))?;
    Ok(Client::new(ClientSettings {
        issuer,
        client_id: client_id.to_owned(),
        client_secret: client_secret.clone(),
        secret_in: SecretIn::Body,
    }))
}

fn set(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn not_set(name: &str) -> CallError {
    CallError::halt(
        "not_set_up",
        format!("{name} is not set, so nobody signs in with Google"),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;
    use ever_pinler_plugin_api::plugin::Plugin as _;

    use super::*;
    use crate::Google;

    fn env(pairs: &[(&str, &str)]) -> DeclaredEnv {
        let source: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let env = Env::from_source(source).declared(&Google.manifest().env);
        env.expect("declared")
    }

    #[test]
    fn a_missing_half_leaves_google_out() {
        let whole = [
            (CLIENT_ID, "made-up-google"),
            (CLIENT_SECRET, "made-up-client-secret"),
        ];
        assert!(client(&env(&whole)).is_ok());
        for left_out in [CLIENT_ID, CLIENT_SECRET] {
            let half: Vec<(&str, &str)> = whole
                .into_iter()
                .filter(|(name, _)| *name != left_out)
                .collect();
            let refused = client(&env(&half)).expect_err("not set up");
            assert_eq!(refused.code, "not_set_up");
            assert!(refused.log.contains(left_out), "{}", refused.log);
            assert!(!refused.log.contains("made-up-client-secret"));
        }
        let blank = [(CLIENT_ID, "made-up-google"), (CLIENT_SECRET, " ")];
        assert!(client(&env(&blank)).is_err());
    }
}
