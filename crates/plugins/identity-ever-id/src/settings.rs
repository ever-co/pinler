// SPDX-License-Identifier: Apache-2.0
//! The three settings of Ever ID. Ever ID is there when all three are; a missing half leaves it out, as the sign-in
//! settings do.

use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_oidc::{Client, ClientSettings, SecretIn};
use url::Url;

/// The origin of Ever ID.
pub const ISSUER: &str = "PINLER_EVER_ID_ISSUER";
/// The client id of this server there.
pub const CLIENT_ID: &str = "PINLER_EVER_ID_CLIENT_ID";
/// The client secret.
pub const CLIENT_SECRET: &str = "PINLER_EVER_ID_CLIENT_SECRET";

/// The client of the issuer the settings name.
pub(crate) fn client(env: &DeclaredEnv) -> Answer<Client> {
    let issuer = set(env.get(ISSUER)).ok_or_else(|| not_set(ISSUER))?;
    let issuer = Url::parse(issuer).map_err(|_| not_set(ISSUER))?;
    let client_id = set(env.get(CLIENT_ID)).ok_or_else(|| not_set(CLIENT_ID))?;
    let secret = env.secret(CLIENT_SECRET);
    let client_secret = secret.filter(|secret| !secret.reveal().trim().is_empty());
    let client_secret = client_secret.ok_or_else(|| not_set(CLIENT_SECRET))?;
    Ok(Client::new(ClientSettings {
        issuer,
        client_id: client_id.to_owned(),
        client_secret: client_secret.clone(),
        secret_in: SecretIn::Header,
    }))
}

fn set(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

fn not_set(name: &str) -> CallError {
    CallError::halt(
        "not_set_up",
        format!("{name} is not set, so nobody signs in with Ever ID"),
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;
    use ever_pinler_plugin_api::plugin::Plugin as _;

    use super::*;
    use crate::EverId;

    fn env(pairs: &[(&str, &str)]) -> DeclaredEnv {
        let source: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let env = Env::from_source(source).declared(&EverId.manifest().env);
        env.expect("declared")
    }

    #[test]
    fn a_missing_half_leaves_ever_id_out() {
        let whole = [
            (ISSUER, "https://id.example.test"),
            (CLIENT_ID, "pinler"),
            (CLIENT_SECRET, "made-up-client-secret"),
        ];
        assert!(client(&env(&whole)).is_ok());
        for left_out in [ISSUER, CLIENT_ID, CLIENT_SECRET] {
            let half: Vec<(&str, &str)> = whole
                .into_iter()
                .filter(|(name, _)| *name != left_out)
                .collect();
            let refused = client(&env(&half)).expect_err("not set up");
            assert_eq!(refused.code, "not_set_up");
            assert!(refused.log.contains(left_out), "{}", refused.log);
            assert!(!refused.log.contains("made-up-client-secret"));
        }
        let blank = [
            (ISSUER, "https://id.example.test"),
            (CLIENT_ID, "pinler"),
            (CLIENT_SECRET, " "),
        ];
        assert!(client(&env(&blank)).is_err());
    }
}
