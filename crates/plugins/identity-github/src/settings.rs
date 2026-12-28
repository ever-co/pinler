// SPDX-License-Identifier: Apache-2.0
//! The two settings of GitHub. GitHub is there when both are; a missing half leaves it out, as the sign-in settings do.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_oidc::{OAuthClient, OAuthSettings, installation};

/// The client id of this server at GitHub.
pub const CLIENT_ID: &str = "PINLER_AUTH_GITHUB_CLIENT_ID";
/// The client secret.
pub const CLIENT_SECRET: &str = "PINLER_AUTH_GITHUB_CLIENT_SECRET";

/// Where a browser signs in, the same for every installation.
pub const AUTHORIZATION: &str = "https://github.com/login/oauth/authorize";
/// Where the code is exchanged.
pub const TOKEN: &str = "https://github.com/login/oauth/access_token";

/// The client of GitHub.
pub(crate) fn client(env: &DeclaredEnv) -> Answer<OAuthClient> {
    let (client_id, client_secret) = installation(env, [CLIENT_ID, CLIENT_SECRET], "GitHub")?;
    Ok(OAuthClient::new(OAuthSettings {
        authorization: crate::address(AUTHORIZATION)?,
        token: crate::address(TOKEN)?,
        client_id,
        client_secret,
        uses_proof_key: true,
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;
    use ever_pinler_plugin_api::plugin::Plugin as _;

    use super::*;
    use crate::GitHub;

    fn env(pairs: &[(&str, &str)]) -> DeclaredEnv {
        let source: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let env = Env::from_source(source).declared(&GitHub.manifest().env);
        env.expect("declared")
    }

    #[test]
    fn a_missing_half_leaves_github_out() {
        let whole = [
            (CLIENT_ID, "made-up-github"),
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
        let blank = [(CLIENT_ID, "made-up-github"), (CLIENT_SECRET, " ")];
        assert!(client(&env(&blank)).is_err());
    }
}
