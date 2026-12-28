// SPDX-License-Identifier: Apache-2.0
//! The ways into this installation.

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Which ways to sign in are open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SignInMethods {
    /// With Ever ID.
    pub ever_id: bool,
    /// With an address and a password.
    pub email_password: bool,
    /// With a link in a mail.
    pub magic_link: bool,
    /// The ids of the other providers, in the order of their buttons.
    pub social: Vec<String>,
}

impl SignInMethods {
    /// Whether any way to sign in is open.
    #[must_use]
    pub fn any(&self) -> bool {
        let has_social = !self.social.is_empty();
        [
            self.ever_id,
            self.email_password,
            self.magic_link,
            has_social,
        ]
        .contains(&true)
    }
}

/// A role of the public demo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DemoRoleOffer {
    /// Its id, for example `founder`.
    pub id: String,
    /// What its button says.
    pub label: String,
    /// What a person sees as this role.
    pub description: String,
}

/// What an installation that is a demo offers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct DemoOffer {
    /// The hours between two resets.
    pub reset_hours: u32,
    /// Its roles.
    pub roles: Vec<DemoRoleOffer>,
    /// Where a person makes an account of their own.
    pub sign_up_url: String,
}

/// The ways into this installation, as the sign-in screen and the first page need them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignInOffer {
    /// The ways to sign in.
    pub methods: SignInMethods,
    /// The demo. None on every other installation.
    pub demo: Option<DemoOffer>,
}

contract! {
    /// The ways into this installation, for whoever draws the door.
    pub trait SignIn = "identity.sign-in" @ 1, Service {
        /// What the operator switched on. It reads settings and no table.
        fn offer(Nothing) -> SignInOffer as "offer", resend Safe;
    }
}
