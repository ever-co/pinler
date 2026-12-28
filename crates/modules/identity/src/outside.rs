// SPDX-License-Identifier: Apache-2.0
//! Signing in with the account of another server, and connecting one to an account: the start, and the return of the
//! browser with the rules of who may come in. What went wrong goes to the error address of the start with the code the
//! old server wrote there; a return nobody started goes to the error page of this server.

use std::sync::Arc;

use axum::Json;
use axum::http::{HeaderMap, HeaderValue};
use axum::response::Response;
use ever_pinler_auth::derive::DerivedKeys;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::id::PersonId;
use ever_pinler_db::{DbErr, Txn};
use ever_pinler_http::{ApiError, ApiResult};
use ever_pinler_identity_api::{SignInMethods, sign_in_is_off};
use ever_pinler_identity_provider_api::{
    AddressProof, IdentityProvider, Profile, ProviderDescription, Return, SignOut, Start, Token,
};
use ever_pinler_module_api::ModuleContext;
use sea_orm::EntityTrait as _;
use url::Url;
use url::form_urlencoded::Serializer;

use crate::accounts::{self, Joining};
use crate::answers::{found, with_cookies};
use crate::attempts::{self, Begun, Taken, Values};
use crate::checks::{Members, query_members};
use crate::connections;
use crate::cookies;
use crate::hand_over::hand_over;
use crate::refusals::provider_is_off;
use crate::sessions::{self, Client, Opening};
use crate::surface::Admitted;
use crate::tables::attempt::Purpose;
use crate::tables::person;
use crate::views::{NavigationView, SignOutView};

/// The provider whose id stands in the settings of its own.
const EVER_ID: &str = "ever-id";
/// The error page of this server, for a return whose start is not known.
const ERROR_PAGE: &str = "/api/auth/error";
/// Why an address that was not proven does not come in.
const NOT_PROVEN: &str = "Verify your email address with your identity provider.";

/// A provider the operator set up, with what it says about itself.
pub(crate) struct Found {
    contract: Arc<dyn IdentityProvider>,
    description: ProviderDescription,
}

/// What a start asks for.
pub(crate) struct Asking<'a> {
    pub(crate) provider: &'a str,
    pub(crate) return_to: &'a str,
    pub(crate) error_to: Option<&'a str>,
    /// Whether the answer also sends the browser on.
    pub(crate) redirect: bool,
    /// Whether the person wants a new account at the provider.
    pub(crate) registration: bool,
    /// Who connects, with the session they connect in. None for a sign-in.
    pub(crate) person: Option<(PersonId, uuid::Uuid)>,
}

/// Whether the operator set this provider up.
pub(crate) fn is_open(methods: &SignInMethods, id: &str) -> bool {
    let is_ever_id = id == EVER_ID && methods.ever_id;
    is_ever_id || methods.social.iter().any(|one| one == id)
}

/// The provider of this id, when the operator set it up and the installation built it.
pub(crate) async fn provider(
    cx: &ModuleContext,
    methods: &SignInMethods,
    id: &str,
) -> ApiResult<Option<Found>> {
    if !is_open(methods, id) {
        return Ok(None);
    }
    let built = cx
        .installation_contributions::<dyn IdentityProvider>()
        .await?;
    let call = cx.installation_call();
    for one in built.working {
        let description = one.contract.describe(&call, Nothing {}).await;
        let Ok(description) = description else {
            continue;
        };
        if description.id == id {
            let contract = one.contract;
            return Ok(Some(Found {
                contract,
                description,
            }));
        }
    }
    Ok(None)
}

/// Starts at a provider: the address of the provider, and the cookie that ties the return to this browser.
pub(crate) async fn start(
    cx: &ModuleContext,
    admitted: &Admitted,
    asking: Asking<'_>,
) -> ApiResult<Response> {
    let settings = &admitted.settings;
    let keys = settings.keys.as_ref().ok_or_else(sign_in_is_off)?;
    let found = provider(cx, &settings.offer.methods, asking.provider).await?;
    let Some(found) = found else {
        return Err(provider_is_off().into());
    };
    let values = Values::new()?;
    let start = Start {
        callback: callback(&admitted.public, asking.provider)?,
        state: values.state.clone(),
        nonce: values.nonce.clone(),
        challenge: values.challenge(),
        registration: asking.registration,
    };
    let call = cx.installation_call();
    let address = found.contract.start(&call, start).await;
    let Ok(address) = address else {
        tracing::warn!(
            provider = asking.provider,
            "the provider did not give its address"
        );
        return Err(provider_is_off().into());
    };
    let begun = Begun {
        provider: asking.provider,
        purpose: if asking.person.is_some() {
            Purpose::Connect
        } else {
            Purpose::SignIn
        },
        person: asking.person,
        return_to: asking.return_to,
        error_to: asking.error_to,
    };
    let txn = cx.db().plain_txn().await?;
    attempts::keep(&txn, cx, keys, &values, begun).await?;
    txn.commit().await?;
    let navigation = NavigationView::new(address.to_string(), asking.redirect);
    let cookie = cookies::of_attempt(values.state.reveal(), settings.is_encrypted);
    Ok(with_cookies(vec![cookie], Json(navigation)))
}

/// The browser is back from a provider.
pub(crate) async fn finish(
    cx: &ModuleContext,
    admitted: &Admitted,
    headers: &HeaderMap,
    client: Client,
    provider_id: &str,
    query: Option<&str>,
) -> ApiResult<Response> {
    let settings = &admitted.settings;
    let keys = settings.keys.as_ref().ok_or_else(sign_in_is_off)?;
    let members = query_members(query);
    let query = Members::of_query(&members);
    let state = query.optional_text("state")?;
    let page = error_page(&admitted.public)?;
    let Some(state) = state else {
        return Ok(found(&with_error(&page, "state_not_found", None)));
    };
    let txn = cx.db().plain_txn().await?;
    let taken = attempts::take(&txn, keys, state).await?;
    txn.commit().await?;
    let Some(taken) = taken else {
        return Ok(found(&with_error(&page, "state_mismatch", None)));
    };
    let sent = cookies::sent_attempt(headers, settings.is_encrypted);
    let back = Back {
        to: taken.error_to.clone().unwrap_or(page),
        cookies: sent
            .is_some()
            .then(|| cookies::attempt_cleared(settings.is_encrypted))
            .into_iter()
            .collect(),
    };
    let is_same_browser = sent.as_deref() == Some(state);
    let is_in_time = cx.now() <= taken.ends_at;
    if !is_same_browser || !is_in_time || taken.provider != provider_id {
        return Ok(back.refused("state_mismatch", None));
    }
    if let Some(error) = query.optional_text("error")? {
        let description = query.optional_text("error_description")?;
        return Ok(back.refused(error, description));
    }
    let Some(code) = query.optional_text("code")? else {
        return Ok(back.refused("no_code", None));
    };
    let outside = provider(cx, &settings.offer.methods, provider_id).await?;
    let Some(outside) = outside else {
        return Ok(back.refused("unable_to_get_user_info", None));
    };
    let returned = Return {
        callback: callback(&admitted.public, provider_id)?,
        code: Token::new(code),
        issuer: query.optional_text("iss")?.map(str::to_owned),
        nonce: taken.nonce.clone(),
        proof_key: taken.proof_key.clone(),
    };
    let call = cx.installation_call();
    let profile = match outside.contract.finish(&call, returned).await {
        Ok(Ok(profile)) => profile,
        Ok(Err(refused)) => return Ok(back.refused(refused.code(), None)),
        Err(_) => return Ok(back.refused("unable_to_get_user_info", None)),
    };
    let back_from = BackFrom {
        cx,
        admitted,
        keys,
        found: &outside,
        profile: &profile,
        taken: &taken,
    };
    let came = match taken.purpose {
        Purpose::SignIn => back_from.sign_in(client).await?,
        Purpose::Connect => back_from.connect().await?,
    };
    match came {
        Came::In(mut cookies) => {
            let mut all = back.cookies;
            all.append(&mut cookies);
            Ok(with_cookies(all, found(&taken.return_to)))
        }
        Came::Refused(code, description) => Ok(back.refused(code, description)),
    }
}

/// Where the browser ends its session at the provider of a person who connected one that has such an address. None
/// where none does, or none answers.
pub(crate) async fn sign_out_address(
    cx: &ModuleContext,
    admitted: &Admitted,
    txn: &Txn,
    keys: &DerivedKeys,
    person: PersonId,
) -> ApiResult<Option<SignOutView>> {
    let methods = &admitted.settings.offer.methods;
    let identity = connections::identity_token(txn, keys, person, EVER_ID).await?;
    let Some(identity) = identity else {
        return Ok(None);
    };
    let found = provider(cx, methods, EVER_ID).await?;
    let Some(found) = found else {
        return Ok(None);
    };
    let return_to = admitted.public.join("/");
    let return_to = return_to.map_err(|_| sign_in_is_off())?;
    let asked = SignOut {
        identity: Some(identity),
        return_to,
    };
    let call = cx.installation_call();
    let address = found.contract.sign_out(&call, asked).await;
    let address = address.ok().flatten();
    Ok(address.map(|address| SignOutView::at_provider(address.to_string())))
}

/// How the return ended.
enum Came {
    /// With these cookies beside the one of the attempt.
    In(Vec<HeaderValue>),
    /// With the code, and maybe a sentence, of what went wrong.
    Refused(&'static str, Option<&'static str>),
}

/// The person a provider sent back, and what this server knows of the attempt.
struct BackFrom<'a> {
    cx: &'a ModuleContext,
    admitted: &'a Admitted,
    keys: &'a DerivedKeys,
    found: &'a Found,
    profile: &'a Profile,
    taken: &'a Taken,
}

impl BackFrom<'_> {
    /// A sign-in: the person of this account there, or a new one when nobody has the address yet.
    async fn sign_in(&self, client: Client) -> ApiResult<Came> {
        let Some(address) = self.profile.email.as_deref() else {
            return Ok(Came::Refused("email_not_found", None));
        };
        let provider = &self.found.description.id;
        let txn = self.cx.db().plain_txn().await?;
        let connected = connections::of_subject(&txn, provider, &self.profile.subject).await?;
        let is_known_without_proof = self.found.description.address_proof == AddressProof::Never;
        let may_come = self.profile.email_proven || (is_known_without_proof && connected.is_some());
        if !may_come {
            return Ok(Came::Refused("email_not_verified", Some(NOT_PROVEN)));
        }
        let person = match connected {
            Some(connected) => {
                let person = PersonId(connected.person_id);
                let tokens = &self.profile.tokens;
                connections::renew(&txn, self.cx, self.keys, connected, tokens).await?;
                person
            }
            None => match self.joined(&txn, address).await? {
                Ok(person) => person,
                Err(came) => return Ok(came),
            },
        };
        let settings = &self.admitted.settings;
        let sent = self.admitted.sent_session.as_deref();
        hand_over(&txn, self.cx, settings, sent, person).await?;
        let opening = Opening {
            id: self.cx.ids().next(),
            person,
            remembered: true,
            now: self.cx.now(),
            client: &client,
        };
        let opened = sessions::open(&txn, self.keys, opening).await?;
        txn.commit().await?;
        let cookies = cookies::of_session(&opened, settings.is_encrypted);
        Ok(Came::In(cookies))
    }

    /// A new person with the account there, unless the address is somebody's already or the provider opens none.
    async fn joined(&self, txn: &Txn, address: &str) -> Result<Result<PersonId, Came>, DbErr> {
        let address = accounts::kept_form(address);
        if accounts::by_address(txn, &address).await?.is_some() {
            return Ok(Err(Came::Refused("account_not_linked", None)));
        }
        if !self.found.description.opens_accounts {
            return Ok(Err(Came::Refused("signup_disabled", None)));
        }
        let joining = Joining {
            name: self.profile.name.as_deref().unwrap_or_default(),
            address: &address,
            proven: true,
            password: None,
        };
        let joined = accounts::join(txn, self.cx, joining).await?;
        let person = PersonId(joined.id);
        let provider = &self.found.description.id;
        connections::add(txn, self.cx, self.keys, person, provider, self.profile).await?;
        Ok(Ok(person))
    }

    /// A connection to the account of the person who started it, while the session they started in lives.
    async fn connect(&self) -> ApiResult<Came> {
        let Some((person, session)) = self.taken.person else {
            return Ok(Came::Refused("unable_to_link_account", None));
        };
        let txn = self.cx.db().plain_txn().await?;
        if !sessions::lives_by_id(&txn, session, self.cx.now()).await? {
            return Ok(Came::Refused("unable_to_link_account", None));
        }
        let Some(address) = self.profile.email.as_deref() else {
            return Ok(Came::Refused("email_not_found", None));
        };
        let is_known_without_proof = self.found.description.address_proof == AddressProof::Never;
        if !self.profile.email_proven && !is_known_without_proof {
            return Ok(Came::Refused("email_not_verified", Some(NOT_PROVEN)));
        }
        let own = person::Entity::find_by_id(person.uuid())
            .one(txn.conn())
            .await?;
        let own = own
            .and_then(|own| own.email)
            .map(|own| accounts::kept_form(&own));
        if own != Some(accounts::kept_form(address)) {
            return Ok(Came::Refused("email_does_not_match", None));
        }
        let provider = &self.found.description.id;
        let connected = connections::of_subject(&txn, provider, &self.profile.subject).await?;
        match connected {
            Some(connected) if connected.person_id != person.uuid() => {
                return Ok(Came::Refused(
                    "account_already_linked_to_different_user",
                    None,
                ));
            }
            Some(connected) => {
                let tokens = &self.profile.tokens;
                connections::renew(&txn, self.cx, self.keys, connected, tokens).await?;
            }
            None => {
                connections::add(&txn, self.cx, self.keys, person, provider, self.profile).await?;
            }
        }
        txn.commit().await?;
        Ok(Came::In(Vec::new()))
    }
}

/// Sends the browser to the error address of its start, clearing the cookie of the attempt where it sent one.
struct Back {
    to: String,
    cookies: Vec<HeaderValue>,
}

impl Back {
    fn refused(self, code: &str, description: Option<&str>) -> Response {
        let to = with_error(&self.to, code, description);
        with_cookies(self.cookies, found(&to))
    }
}

/// The address with the code of what went wrong, and its sentence where there is one.
fn with_error(to: &str, code: &str, description: Option<&str>) -> String {
    let mut query = Serializer::new(String::new());
    query.append_pair("error", code);
    if let Some(description) = description {
        query.append_pair("error_description", description);
    }
    let joint = if to.contains('?') { '&' } else { '?' };
    format!("{to}{joint}{}", query.finish())
}

/// The address a provider sends the browser back to.
fn callback(public: &Url, provider: &str) -> ApiResult<Url> {
    let path = format!("/api/auth/callback/{provider}");
    public
        .join(&path)
        .map_err(|_| ApiError::from(sign_in_is_off()))
}

fn error_page(public: &Url) -> ApiResult<String> {
    let page = public
        .join(ERROR_PAGE)
        .map_err(|_| ApiError::from(sign_in_is_off()))?;
    Ok(page.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_error_address_is_written_as_before() {
        let cancelled = with_error(
            "/sign-in",
            "access_denied",
            Some("The person pressed Cancel."),
        );
        assert_eq!(
            cancelled,
            "/sign-in?error=access_denied&error_description=The+person+pressed+Cancel."
        );
        let failed = with_error("/settings?failed=1", "email_does_not_match", None);
        assert_eq!(failed, "/settings?failed=1&error=email_does_not_match");
    }

    #[test]
    fn a_provider_is_open_where_the_operator_set_it_up() {
        let methods = SignInMethods {
            ever_id: true,
            email_password: false,
            magic_link: false,
            social: vec!["google".to_owned()],
        };
        assert!(is_open(&methods, "ever-id"));
        assert!(is_open(&methods, "google"));
        assert!(!is_open(&methods, "github"));
        let closed = SignInMethods {
            ever_id: false,
            ..methods
        };
        assert!(!is_open(&closed, "ever-id"));
    }
}
