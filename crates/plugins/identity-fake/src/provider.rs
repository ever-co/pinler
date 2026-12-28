// SPDX-License-Identifier: Apache-2.0
//! The provider, and the server behind it.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ever_pinler_core::contract::{Answer, Call, CallError, Nothing};
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, ProviderTokens, Return,
    ReturnRefused, SignOut, Start, Token,
};
use sha2::{Digest, Sha256};
use url::Url;

/// How the installation is called at the other server.
pub const CLIENT_ID: &str = "made-up-client";

/// The other server.
pub const ISSUER: &str = "https://accounts.example.com";

/// Somebody with an account at the other server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FakeAccount {
    /// What tells this account from every other one.
    pub subject: String,
    /// Their address.
    pub email: Option<String>,
    /// Whether the server says that the address was checked.
    pub email_proven: bool,
    /// How they are called.
    pub name: Option<String>,
}

/// A provider that knows the accounts a test names. A copy shares them.
#[derive(Debug, Clone)]
pub struct FakeProvider {
    description: ProviderDescription,
    server: Arc<Mutex<Server>>,
}

#[derive(Debug, Default)]
struct Server {
    grants: BTreeMap<String, Grant>,
    given: u64,
}

/// What a code stands for.
#[derive(Debug)]
struct Grant {
    account: FakeAccount,
    callback: String,
    challenge: Option<String>,
    nonce: Option<String>,
}

impl Default for FakeProvider {
    /// One that proves addresses, opens accounts and uses everything a provider can use.
    fn default() -> Self {
        let scopes = ["openid", "profile", "email"];
        Self::new(ProviderDescription {
            id: "made-up".to_owned(),
            label: "Made-up".to_owned(),
            scopes: scopes.map(str::to_owned).to_vec(),
            address_proof: AddressProof::Claim,
            opens_accounts: true,
            uses_proof_key: true,
            uses_nonce: true,
            has_registration: true,
        })
    }
}

impl FakeProvider {
    /// One that is as its description says.
    #[must_use]
    pub fn new(description: ProviderDescription) -> Self {
        Self {
            description,
            server: Arc::default(),
        }
    }

    /// Lets somebody sign in at the other server, to which `address` led, and gives the code the browser comes back with.
    #[must_use]
    pub fn visit(&self, address: &Url, account: FakeAccount) -> Token {
        let nonce = member(address, "nonce");
        self.visit_with_nonce(address, account, nonce)
    }

    /// The same, when the server puts this nonce into its signed token, or none.
    #[must_use]
    pub fn visit_with_nonce(
        &self,
        address: &Url,
        account: FakeAccount,
        nonce: Option<String>,
    ) -> Token {
        let grant = Grant {
            account,
            callback: member(address, "redirect_uri").unwrap_or_default(),
            challenge: member(address, "code_challenge"),
            nonce,
        };
        let mut server = self.server();
        server.given += 1;
        let code = format!("made-up-code-{}", server.given);
        server.grants.insert(code.clone(), grant);
        Token::new(code)
    }

    fn server(&self) -> MutexGuard<'_, Server> {
        self.server.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn profile(&self, code: &str, account: FakeAccount) -> Profile {
        let says_so = self.description.address_proof != AddressProof::Never;
        let is_proven = says_so && account.email.is_some() && account.email_proven;
        Profile {
            subject: account.subject,
            email: account.email,
            email_proven: is_proven,
            name: account.name,
            picture: None,
            tokens: ProviderTokens {
                access: Token::new(format!("access-for-{code}")),
                refresh: None,
                identity: self
                    .description
                    .uses_nonce
                    .then(|| Token::new(format!("identity-for-{code}"))),
                scope: Some(self.description.scopes.join(" ")),
                access_ends_at: None,
                refresh_ends_at: None,
            },
        }
    }
}

fn member(address: &Url, name: &str) -> Option<String> {
    let mut members = address.query_pairs();
    let found = members.find(|(member, _)| member == name);
    found.map(|(_, value)| value.into_owned())
}

fn challenge_of(proof_key: &Token) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(proof_key.reveal()))
}

fn at_issuer(path: &str) -> Answer<Url> {
    let address = Url::parse(ISSUER).and_then(|issuer| issuer.join(path));
    address.map_err(|error| CallError::permanent("bad_address", error.to_string()))
}

#[async_trait]
impl IdentityProvider for FakeProvider {
    async fn describe(&self, _: &Call, _: Nothing) -> Answer<ProviderDescription> {
        Ok(self.description.clone())
    }

    async fn start(&self, _: &Call, start: Start) -> Answer<Url> {
        let mut address = at_issuer("/authorize")?;
        let scope = self.description.scopes.join(" ");
        let mut members = address.query_pairs_mut();
        members
            .append_pair("response_type", "code")
            .append_pair("client_id", CLIENT_ID)
            .append_pair("redirect_uri", start.callback.as_str())
            .append_pair("scope", &scope)
            .append_pair("state", start.state.reveal());
        if self.description.uses_proof_key {
            members
                .append_pair("code_challenge", &start.challenge)
                .append_pair("code_challenge_method", "S256");
        }
        if self.description.uses_nonce {
            members.append_pair("nonce", start.nonce.reveal());
        }
        if self.description.has_registration && start.registration {
            members.append_pair("prompt", "create");
        }
        drop(members);
        Ok(address)
    }

    async fn finish(&self, _: &Call, back: Return) -> Answer<Result<Profile, ReturnRefused>> {
        let is_other = back.issuer.as_ref().is_some_and(|issuer| issuer != ISSUER);
        if is_other {
            return Ok(Err(ReturnRefused::IssuerMismatch));
        }
        let code = back.code.reveal();
        let Some(grant) = self.server().grants.remove(code) else {
            return Ok(Err(ReturnRefused::InvalidCode));
        };
        let fits = |challenge: &String| *challenge == challenge_of(&back.proof_key);
        let is_tied = grant.challenge.as_ref().is_none_or(fits);
        if !is_tied || grant.callback != back.callback.as_str() {
            return Ok(Err(ReturnRefused::InvalidCode));
        }
        let is_answer = grant.nonce.as_deref() == Some(back.nonce.reveal());
        if self.description.uses_nonce && !is_answer {
            return Ok(Err(ReturnRefused::UnableToGetUserInfo));
        }
        Ok(Ok(self.profile(code, grant.account)))
    }

    async fn sign_out(&self, _: &Call, sign_out: SignOut) -> Answer<Option<Url>> {
        let mut address = at_issuer("/sign-out")?;
        let mut members = address.query_pairs_mut();
        members.append_pair("post_logout_redirect_uri", sign_out.return_to.as_str());
        if let Some(identity) = &sign_out.identity {
            members.append_pair("id_token_hint", identity.reveal());
        }
        drop(members);
        Ok(Some(address))
    }
}
