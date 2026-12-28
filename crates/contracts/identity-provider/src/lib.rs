// SPDX-License-Identifier: Apache-2.0
//! The seam for signing in with an account people have elsewhere.
//!
//! A provider is a plugin. It says where to send a browser and who came back, and nothing more: who may come in, which
//! accounts belong together and what is stored is decided by the module `identity`. It never sees the database.
//!
//! `identity` makes the values that tie a return to its start: `state`, the nonce and the proof key. It sends the first
//! two and the challenge of the proof key to every provider; [`ProviderDescription`] says which of them it uses.

#[cfg(feature = "testing")]
pub mod testing;
mod token;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;

pub use token::Token;

/// What shows that an address belongs to the person who came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressProof {
    /// The provider says so beside the address.
    Claim,
    /// The provider has a list of addresses, and says it for each of them.
    AddressList,
    /// Nothing. The provider gives an address and does not say whether it was checked.
    Never,
}

/// What a provider says about itself. It never changes while the program runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four answers about a provider, and each is asked on its own"
)]
pub struct ProviderDescription {
    /// Its id, lower-case words joined by hyphens. It stands in the address people come back to and beside every saved
    /// connection, so it stays.
    pub id: String,
    /// The name on its button.
    pub label: String,
    /// What it asks the person to agree to.
    pub scopes: Vec<String>,
    /// What shows that an address belongs to the person.
    pub address_proof: AddressProof,
    /// Whether somebody who is not known yet may open an account with it. Never without a proof of the address.
    pub opens_accounts: bool,
    /// Whether the exchange of the code is tied to its start by a proof key.
    pub uses_proof_key: bool,
    /// Whether the answer carries the nonce back in a signed token.
    pub uses_nonce: bool,
    /// Whether it can open its own registration form at once.
    pub has_registration: bool,
}

/// What a start at a provider is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Start {
    /// Where the provider sends the browser back to.
    pub callback: Url,
    /// Comes back as it is.
    pub state: Token,
    /// Comes back inside the signed token.
    pub nonce: Token,
    /// The SHA-256 of the proof key, in base64url. The key itself is told at the end.
    pub challenge: String,
    /// Whether the person wants a new account there. Without [`ProviderDescription::has_registration`] it means nothing.
    pub registration: bool,
}

/// What came back with the browser, beside what was kept since the start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Return {
    /// The same address as at the start.
    pub callback: Url,
    /// The code, which is good for one exchange.
    pub code: Token,
    /// The issuer named in the address, by providers that name one there.
    #[serde(default)]
    pub issuer: Option<String>,
    /// The nonce of the start.
    pub nonce: Token,
    /// The proof key behind the challenge of the start.
    pub proof_key: Token,
}

/// What a provider handed out for later calls. `identity` seals all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProviderTokens {
    /// For calls in the name of the person.
    pub access: Token,
    /// Gets a new access token.
    #[serde(default)]
    pub refresh: Option<Token>,
    /// Who the person is, signed.
    #[serde(default)]
    pub identity: Option<Token>,
    /// What the person agreed to, as the provider wrote it.
    #[serde(default)]
    pub scope: Option<String>,
    /// When the access token ends.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub access_ends_at: Option<OffsetDateTime>,
    /// When the refresh token ends.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schemars(with = "Option<String>", extend("format" = "date-time"))]
    pub refresh_ends_at: Option<OffsetDateTime>,
}

/// Who came back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Profile {
    /// The person at this provider. It stays when they change their name or their address, and nobody else ever has it.
    pub subject: String,
    /// The address, as the provider wrote it.
    #[serde(default)]
    pub email: Option<String>,
    /// Whether the provider has proven that the address is theirs. Not proven unless the provider said it.
    pub email_proven: bool,
    /// How they are called.
    #[serde(default)]
    pub name: Option<String>,
    /// A picture of them.
    #[serde(default)]
    pub picture: Option<Url>,
    /// What the provider handed out.
    pub tokens: ProviderTokens,
}

/// Why nobody came back. The codes stand in the address of the error page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReturnRefused {
    /// The provider did not take the code or the proof key.
    InvalidCode,
    /// The address names another issuer, so another provider answered.
    IssuerMismatch,
    /// The provider took the code, and what it then said about the person does not hold: a wrong signature, audience or
    /// nonce, an identity that has ended, or no person at all.
    UnableToGetUserInfo,
}

impl ReturnRefused {
    /// The code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::InvalidCode => "invalid_code",
            Self::IssuerMismatch => "issuer_mismatch",
            Self::UnableToGetUserInfo => "unable_to_get_user_info",
        }
    }
}

/// Where a browser goes after it has signed out here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SignOut {
    /// The signed token of the sign-in, when one was kept.
    #[serde(default)]
    pub identity: Option<Token>,
    /// Where the provider sends the browser back to.
    pub return_to: Url,
}

contract! {
    /// An account people have elsewhere.
    pub trait IdentityProvider = "identity-provider" @ 1, Contribution {
        /// What it is. It asks nobody.
        fn describe(Nothing) -> ProviderDescription as "describe", resend Safe;
        /// The address at the provider a browser goes to. It holds nothing a browser said besides the registration, and no
        /// secret of this installation.
        ///
        /// A provider whose addresses have to be read first reads them here, and again after a failure.
        fn start(Start) -> Url as "start", resend Safe;
        /// Exchanges the code for the person, or says why nobody came back.
        fn finish(Return) -> Result<Profile, ReturnRefused> as "finish", resend Never;
        /// Where the browser ends its session at the provider, for one that has such an address.
        fn sign_out(SignOut) -> Option<Url> as "sign-out", resend Safe;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_has_the_code_the_error_page_knows() {
        for refused in [
            ReturnRefused::InvalidCode,
            ReturnRefused::IssuerMismatch,
            ReturnRefused::UnableToGetUserInfo,
        ] {
            let json = serde_json::to_value(refused).expect("a refusal");
            assert_eq!(json, refused.code());
        }
    }
}
