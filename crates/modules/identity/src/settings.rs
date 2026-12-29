// SPDX-License-Identifier: Apache-2.0
//! What the operator set about signing in, as this module works with it.
//!
//! The server reads the same variables when it starts and stops over one that makes no sense, so here they are only
//! read again. Where they cannot be read all the same, nobody can sign in.

use std::collections::BTreeMap;

use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_auth::settings::{
    self, AuthSettings, Binding, DemoSettings, Installation, VisitorLimits,
};
use ever_pinler_core::env::{DeclaredEnv, EnvVar, Source};
use ever_pinler_core::id::PersonId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::secret::Secret;
use ever_pinler_identity_api::{DemoOffer, DemoRoleOffer, SignInMethods, SignInOffer};
use ever_pinler_module_api::ModuleContext;
use url::Url;

/// The keys of the operator. This module never sees them. The reader wants one where nobody can sign in, so it gets one
/// that opens nothing.
const API_KEYS: &str = "PINLER_API_KEYS";
const ANY_KEY: &str = r#"{"operator":"no-key-of-the-operator-is-read-here"}"#;
/// What seals the session of such a key. Nor this.
const WEB_SESSION_SECRET: &str = "PINLER_WEB_SESSION_SECRET";
const PUBLIC_URL: &str = "PINLER_PUBLIC_URL";
/// Whether a visitor may start without an account, where somebody can sign in at all.
const ANONYMOUS_START: &str = "PINLER_ANONYMOUS_START";

/// The id of a demo role, what its button says, and what a person sees as this role.
const ROLES: [[&str; 3]; 3] = [
    [
        "marketing-lead",
        "Marketing lead",
        "Follows how AI answers and search results describe one outdoor gear brand.",
    ],
    [
        "agency-strategist",
        "Agency strategist",
        "Researches three client sites and shares one combined report.",
    ],
    [
        "founder",
        "Founder",
        "Launches an open-source tool and lists it in directories.",
    ],
];

/// The variables of this module.
pub(crate) fn variables() -> Vec<EnvVar> {
    let mut variables = settings::variables();
    variables.retain(|one| ![API_KEYS, WEB_SESSION_SECRET].contains(&one.name.as_str()));
    let start = EnvVar::optional(
        ANONYMOUS_START,
        "false: nobody starts without an account, also where somebody can sign in.",
    );
    variables.push(start.or("true"));
    variables
}

/// What is set. The default is an installation where nobody can sign in.
#[derive(Debug, Clone, Default)]
pub(crate) struct IdentitySettings {
    /// The ways in, as the first page shows them.
    pub(crate) offer: SignInOffer,
    /// The keys of everything that opens something. Absent where nobody can sign in.
    pub(crate) keys: Option<DerivedKeys>,
    /// The workspaces the operator named as the own one of a person.
    pub(crate) bindings: BTreeMap<PersonId, WorkspaceName>,
    /// The origin of every sign-in address, which the links in mails and the way back from an outside account name.
    pub(crate) address: Option<Url>,
    /// Whether browsers reach this installation over an encrypted connection.
    pub(crate) is_encrypted: bool,
    /// How far visitors get, where they may start without an account.
    pub(crate) visitors: Option<VisitorLimits>,
}

impl IdentitySettings {
    pub(crate) fn of(cx: &ModuleContext) -> Self {
        let set = Declared {
            env: cx.env(),
            public_url: cx.public_url(),
        };
        // The server has checked them by its own kind already. The most lenient one refuses nothing the server took.
        match AuthSettings::read(&set, Installation::Development) {
            Ok(read) => {
                let start = set.get(ANONYMOUS_START);
                Self::from_read(read).with_start(start.as_deref())
            }
            Err(refusal) => {
                tracing::error!(%refusal, "nobody can sign in");
                Self::default()
            }
        }
    }

    fn from_read(read: AuthSettings) -> Self {
        let demo = read.demo.map(demo_offer);
        let methods = SignInMethods {
            ever_id: read.methods.ever_id,
            email_password: read.methods.email_password,
            magic_link: read.methods.magic_link,
            social: read
                .methods
                .social
                .iter()
                .map(|one| one.id().to_owned())
                .collect(),
        };
        Self {
            keys: read.secret.as_ref().and_then(DerivedKeys::new),
            bindings: read.bindings.into_iter().filter_map(bound).collect(),
            is_encrypted: read
                .address
                .as_ref()
                .is_some_and(|url| url.scheme() == "https"),
            address: read.address,
            visitors: Some(read.visitors),
            offer: SignInOffer { methods, demo },
        }
    }

    /// Visitors start where somebody can sign in, unless the operator wrote `false`.
    fn with_start(mut self, start: Option<&str>) -> Self {
        let is_open = self.keys.is_some() && self.offer.methods.any() && start != Some("false");
        self.visitors = self.visitors.filter(|_| is_open);
        self
    }
}

/// Every person has an id of one form. A binding for any other text concerns nobody.
fn bound(binding: Binding) -> Option<(PersonId, WorkspaceName)> {
    let person = binding.person.parse().ok()?;
    Some((PersonId(person), binding.workspace))
}

fn demo_offer(demo: DemoSettings) -> DemoOffer {
    let roles = ROLES.map(|[id, label, description]| DemoRoleOffer {
        id: id.to_owned(),
        label: label.to_owned(),
        description: description.to_owned(),
    });
    DemoOffer {
        reset_hours: demo.reset_hours,
        roles: roles.into(),
        sign_up_url: demo.sign_up_url,
    }
}

/// The declared variables, for a reader that asks by name alone.
struct Declared<'a> {
    env: &'a DeclaredEnv,
    public_url: Option<&'a Url>,
}

impl Source for Declared<'_> {
    fn get(&self, name: &str) -> Option<String> {
        match name {
            PUBLIC_URL => return self.public_url.map(Url::to_string),
            API_KEYS => return Some(ANY_KEY.to_owned()),
            _ => {}
        }
        let secret = || self.env.secret(name).map(Secret::reveal);
        self.env.get(name).or_else(secret).map(str::to_owned)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_auth::settings::DEMO_ROLES;
    use ever_pinler_core::env::Env;

    use super::*;

    const PERSON: &str = "0192f7a0-0000-7000-8000-000000000001";

    fn read(pairs: &[(&str, &str)], public_url: Option<&str>) -> IdentitySettings {
        let owned = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        let values: HashMap<String, String> = pairs.iter().map(owned).collect();
        let env = Env::from_source(values).declared(&variables());
        let public_url: Option<Url> = public_url.map(|url| url.parse().expect("an address"));
        let set = Declared {
            env: &env.expect("declared variables"),
            public_url: public_url.as_ref(),
        };
        let read = AuthSettings::read(&set, Installation::Development);
        IdentitySettings::from_read(read.expect("readable settings"))
    }

    const fn with_mail() -> [(&'static str, &'static str); 3] {
        [
            (
                "PINLER_AUTH_SECRET",
                "made-up-sign-in-secret-of-the-tests-00",
            ),
            ("PINLER_AUTH_SMTP_URL", "smtp://mail.example.test"),
            ("PINLER_AUTH_EMAIL_FROM", "Pinler <hello@example.test>"),
        ]
    }

    /// Recorded in `identity/switched-off.json` and `start/start.json`: visitors start where somebody signs in, with
    /// the limits the operator set, unless the operator wrote `false`.
    #[test]
    fn visitors_start_where_somebody_signs_in() {
        let set = read(&with_mail(), Some("http://localhost:4311"));
        let limits = VisitorLimits {
            proof_bits: 16,
            daily_limit: 200,
        };
        assert_eq!(set.with_start(Some("true")).visitors, Some(limits));
        let set = read(&with_mail(), Some("http://localhost:4311"));
        assert_eq!(set.with_start(None).visitors, Some(limits));
        let set = read(&with_mail(), Some("http://localhost:4311"));
        assert_eq!(set.with_start(Some("false")).visitors, None);
        let nobody = read(&[], Some("http://localhost:4311"));
        assert_eq!(nobody.with_start(None).visitors, None);
        let mut pairs = with_mail().to_vec();
        pairs.push(("PINLER_ANONYMOUS_PROOF_BITS", "20"));
        pairs.push(("PINLER_ANONYMOUS_DAILY_LIMIT", "0"));
        let set = read(&pairs, Some("http://localhost:4311")).with_start(None);
        let limits = VisitorLimits {
            proof_bits: 20,
            daily_limit: 0,
        };
        assert_eq!(set.visitors, Some(limits));
    }

    #[test]
    fn the_public_address_stands_in_for_the_one_of_sign_in() {
        let set = read(&with_mail(), Some("https://app.example.com/"));
        assert!(set.is_encrypted);
        assert!(set.offer.methods.email_password);
        assert!(set.offer.methods.magic_link);
        assert!(set.keys.is_some());
        let set = read(&with_mail(), Some("http://localhost:4311"));
        assert!(!set.is_encrypted);
    }

    #[test]
    fn a_binding_concerns_the_person_with_this_id() {
        let bindings = format!(r#"{{"{PERSON}":"acme","somebody-of-another-form":"birch"}}"#);
        let set = read(&[("PINLER_AUTH_WORKSPACE_BINDINGS", &bindings)], None);
        assert!(!set.offer.methods.any(), "also where nobody can sign in");
        let person = PersonId(PERSON.parse().expect("an id"));
        let acme = WorkspaceName::from_static("acme");
        assert_eq!(set.bindings, BTreeMap::from([(person, acme)]));
    }

    #[test]
    fn the_demo_offers_its_three_roles() {
        let demo = |sign_up: Option<&str>| {
            let mut pairs = vec![
                ("PINLER_DEMO", "true"),
                (
                    "PINLER_DEMO_SECRET",
                    "made-up-demo-secret-of-the-golden-files-0",
                ),
            ];
            pairs.extend(sign_up.map(|url| ("PINLER_DEMO_SIGN_UP_URL", url)));
            read(&pairs, None).offer.demo.expect("a demo")
        };
        let offered = demo(None);
        let ids: Vec<_> = offered.roles.iter().map(|role| role.id.as_str()).collect();
        assert_eq!(ids, DEMO_ROLES.each_ref().map(|role| role.id));
        assert_eq!(offered.reset_hours, 24);
        let usual = "https://app.pinler.com/account/sign-in?mode=signup";
        assert_eq!(offered.sign_up_url, usual);
        let own = "https://pinler.example.com/sign-up";
        assert_eq!(demo(Some(own)).sign_up_url, own);
        for wrong in ["http://pinler.example.com", "javascript:alert(1)", "here"] {
            assert_eq!(demo(Some(wrong)).sign_up_url, usual, "{wrong}");
        }
    }
}
