// SPDX-License-Identifier: Apache-2.0
//! Every setting of sign-in, with what it is for and whether its value is a secret.

use ever_pinler_core::env::EnvVar;

use super::SocialProvider;

/// The settings this part reads, for the list an operator gets. A secret is never shown, and a value that holds a key
/// counts as one.
#[must_use]
pub fn variables() -> Vec<EnvVar> {
    let mut list = vec![
        EnvVar::optional(
            "PINLER_API_KEYS",
            "A JSON object that gives each workspace name its key. Needed when nobody can sign in and the demo is off.",
        )
        .secret(),
        EnvVar::optional(
            "PINLER_AUTH_URL",
            "The https origin of every sign-in address. Without it, the origin of PINLER_PUBLIC_URL.",
        ),
        EnvVar::optional(
            "PINLER_AUTH_SECRET",
            "At least 32 characters. The keys of sessions, mail links and sign-in attempts are derived from it.",
        )
        .secret(),
        EnvVar::optional(
            "PINLER_AUTH_WORKSPACE_BINDINGS",
            "A JSON object that gives the id of a person the workspace they work in.",
        ),
        EnvVar::optional("PINLER_EVER_ID_ISSUER", "The https origin of Ever ID."),
        EnvVar::optional("PINLER_EVER_ID_CLIENT_ID", "The client id of this server at Ever ID."),
        EnvVar::optional("PINLER_EVER_ID_CLIENT_SECRET", "The client secret of this server at Ever ID.").secret(),
        EnvVar::optional("PINLER_AUTH_SMTP_URL", "The mail server that sends sign-in mail, with its password.").secret(),
        EnvVar::optional("PINLER_AUTH_EMAIL_FROM", "The sender of sign-in mail."),
        EnvVar::optional("PINLER_AUTH_EMAIL_PASSWORD", "false: no sign-in with a password.").or("true"),
        EnvVar::optional("PINLER_AUTH_MAGIC_LINK", "false: no sign-in with a link by mail.").or("true"),
    ];
    for provider in SocialProvider::ALL {
        let [id, secret] = provider.settings();
        let name = provider.id();
        list.push(EnvVar::optional(
            id,
            format!("The client id of this server at {name}."),
        ));
        list.push(
            EnvVar::optional(
                secret,
                format!("The client secret of this server at {name}."),
            )
            .secret(),
        );
    }
    list.extend([
        EnvVar::optional("PINLER_AUTH_RELAY_SECRET", "No longer needed: one server answers the app and the API.")
            .secret(),
        EnvVar::optional("PINLER_DEMO", "true: this server is the public demo.").or("false"),
        EnvVar::optional("PINLER_DEMO_SECRET", "At least 32 characters. The keys of the demo roles are derived from it.")
            .secret(),
        EnvVar::optional("PINLER_DEMO_RESET_HOURS", "The hours between two resets of the demo, from 1 to 720.").or("24"),
        EnvVar::optional(
            "PINLER_DEMO_SIGN_UP_URL",
            "The https address where a person who tried the demo makes an account of their own.",
        ),
        EnvVar::optional(
            "PINLER_ANONYMOUS_PROOF_BITS",
            "How hard the proof of work of a start without an account is, from 1 to 24.",
        )
        .or("16"),
        EnvVar::optional(
            "PINLER_ANONYMOUS_DAILY_LIMIT",
            "How many starts without an account a day allows, from 0 to 100000.",
        )
        .or("200"),
        EnvVar::optional(
            "PINLER_WEB_SESSION_SECRET",
            "At least 32 characters. Seals the session of a key in a browser. Needed on a hosted or self-hosted server.",
        )
        .secret(),
    ]);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_that_opens_something_is_a_secret() {
        let secrets: Vec<String> = variables()
            .into_iter()
            .filter(|variable| variable.secret)
            .map(|variable| variable.name)
            .collect();
        let mut wanted = vec![
            "PINLER_API_KEYS",
            "PINLER_AUTH_SECRET",
            "PINLER_EVER_ID_CLIENT_SECRET",
            "PINLER_AUTH_SMTP_URL",
            "PINLER_AUTH_GOOGLE_CLIENT_SECRET",
            "PINLER_AUTH_GITHUB_CLIENT_SECRET",
            "PINLER_AUTH_FACEBOOK_CLIENT_SECRET",
            "PINLER_AUTH_LINKEDIN_CLIENT_SECRET",
            "PINLER_AUTH_RELAY_SECRET",
            "PINLER_DEMO_SECRET",
            "PINLER_WEB_SESSION_SECRET",
        ];
        let mut found: Vec<&str> = secrets.iter().map(String::as_str).collect();
        found.sort_unstable();
        wanted.sort_unstable();
        assert_eq!(found, wanted);
    }

    #[test]
    fn every_setting_starts_with_the_prefix_once() {
        let names: Vec<String> = variables()
            .into_iter()
            .map(|variable| variable.name)
            .collect();
        assert!(names.iter().all(|name| name.starts_with("PINLER_")));
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), names.len());
    }
}
