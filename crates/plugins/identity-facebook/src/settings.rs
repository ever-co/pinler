// SPDX-License-Identifier: Apache-2.0
//! The two settings of Facebook. It is there when both are; a missing half leaves it out, as the sign-in settings do.

use ever_pinler_core::contract::Answer;
use ever_pinler_core::env::DeclaredEnv;
use ever_pinler_oidc::{OAuthClient, OAuthSettings, installation};

/// The client id of this server at Facebook.
pub const CLIENT_ID: &str = "PINLER_AUTH_FACEBOOK_CLIENT_ID";
/// The client secret.
pub const CLIENT_SECRET: &str = "PINLER_AUTH_FACEBOOK_CLIENT_SECRET";

/// Where a browser signs in, the same for every installation.
pub const AUTHORIZATION: &str = "https://www.facebook.com/v24.0/dialog/oauth";
/// Where the code is exchanged.
pub const TOKEN: &str = "https://graph.facebook.com/v24.0/oauth/access_token";

/// The client of Facebook.
pub(crate) fn client(env: &DeclaredEnv) -> Answer<OAuthClient> {
    let (client_id, client_secret) = installation(env, [CLIENT_ID, CLIENT_SECRET], "Facebook")?;
    Ok(OAuthClient::new(OAuthSettings {
        authorization: crate::address(AUTHORIZATION)?,
        token: crate::address(TOKEN)?,
        client_id,
        client_secret,
        uses_proof_key: false,
    }))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::env::Env;
    use ever_pinler_plugin_api::plugin::Plugin as _;

    use super::*;
    use crate::Facebook;

    fn env(pairs: &[(&str, &str)]) -> DeclaredEnv {
        let source: HashMap<String, String> = pairs
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        let env = Env::from_source(source).declared(&Facebook.manifest().env);
        env.expect("declared")
    }

    #[test]
    fn a_missing_half_leaves_facebook_out() {
        let whole = [
            (CLIENT_ID, "made-up-facebook"),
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
        let blank = [(CLIENT_ID, "made-up-facebook"), (CLIENT_SECRET, " ")];
        assert!(client(&env(&blank)).is_err());
    }
}
