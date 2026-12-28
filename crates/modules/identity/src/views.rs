// SPDX-License-Identifier: Apache-2.0
//! What the operations take and answer.
#![expect(dead_code, reason = "the handlers that use them are not built yet")]

use ever_pinler_identity_api::{DemoOffer, PersonKind, Session, SignInMethods};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::openapi::schema::{Object, ObjectBuilder, Type};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::methods::Described;
use crate::tables::person::{self, Kind};

/// Which ways to sign in are open.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SignInMethods)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MethodsView {
    /// With Ever ID.
    ever_id: bool,
    /// With an address and a password.
    email_password: bool,
    /// With a link in a mail.
    magic_link: bool,
    /// With an account of these, in the order of their buttons.
    social: Vec<SocialProvider>,
}

impl MethodsView {
    pub(crate) fn of(methods: &SignInMethods) -> Self {
        let social = methods.social.iter();
        Self {
            ever_id: methods.ever_id,
            email_password: methods.email_password,
            magic_link: methods.magic_link,
            social: social.filter_map(|id| SocialProvider::of(id)).collect(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SocialProvider {
    Google,
    Github,
    Facebook,
    Linkedin,
}

impl SocialProvider {
    fn of(id: &str) -> Option<Self> {
        match id {
            "google" => Some(Self::Google),
            "github" => Some(Self::Github),
            "facebook" => Some(Self::Facebook),
            "linkedin" => Some(Self::Linkedin),
            _ => None,
        }
    }
}

/// A server somebody signs in with.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SignInProvider)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ProviderView {
    EverId,
    Github,
    Google,
    Facebook,
    Linkedin,
}

/// The roles of a demo installation.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = DemoOffer)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DemoView {
    /// The hours between two resets.
    #[schema(minimum = 1, maximum = 720)]
    reset_hours: u16,
    roles: Vec<DemoRoleView>,
}

/// Each role opens its own workspace of invented research data.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = DemoRole)]
pub(crate) struct DemoRoleView {
    id: String,
    label: String,
    description: String,
}

impl DemoView {
    /// The roles in the order of the offer. The settings keep the hours from 1 to 720.
    pub(crate) fn of(offer: &DemoOffer) -> Self {
        let roles = offer.roles.iter().map(|role| DemoRoleView {
            id: role.id.clone(),
            label: role.label.clone(),
            description: role.description.clone(),
        });
        Self {
            reset_hours: u16::try_from(offer.reset_hours).unwrap_or(u16::MAX),
            roles: roles.collect(),
        }
    }
}

/// Whose session it is, and where they work.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = BrowserSession)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SessionView {
    user_id: String,
    tenant: String,
    /// Present for a visitor who started without an account.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(schema_with = only_true)]
    anonymous: Option<bool>,
    /// When a visitor's workspace is removed unless they sign up.
    #[serde(
        with = "ever_pinler_core::moment::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(nullable = false)]
    expires_at: Option<OffsetDateTime>,
}

impl SessionView {
    /// A person with a proven address, or a visitor with the end of their workspace. Nobody else.
    pub(crate) fn of(session: &Session) -> Option<Self> {
        let person = &session.person;
        let ends_at = match person.kind {
            PersonKind::Account { email_proven: true } => None,
            PersonKind::Visitor { .. } => Some(session.ends_at),
            PersonKind::Account {
                email_proven: false,
            } => return None,
        };
        Some(Self {
            user_id: person.id.uuid().to_string(),
            tenant: person.own_workspace.name.to_string(),
            anonymous: ends_at.map(|_| true),
            expires_at: ends_at,
        })
    }
}

fn only_true() -> Object {
    let yes = ObjectBuilder::new().schema_type(Type::Boolean);
    yes.enum_values(Some([true])).build()
}

/// A short calculation the browser does before a workspace opens.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = VisitorChallenge)]
pub(crate) struct ChallengeView {
    challenge: String,
    /// How many zero bits the proof needs in front.
    #[schema(minimum = 1, maximum = 24)]
    bits: u32,
}

impl ChallengeView {
    pub(crate) const fn of(challenge: String, bits: u32) -> Self {
        Self { challenge, bits }
    }
}

/// The calculation, done.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = VisitorStartInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct VisitorStartInput {
    challenge: String,
    /// SHA-256 of the challenge, a colon and this value starts with the required zero bits.
    #[schema(pattern = "^[0-9a-z]{1,32}$")]
    proof: String,
}

/// What a start led to.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = VisitorStart)]
#[serde(rename_all = "camelCase")]
pub(crate) struct VisitorStartView {
    status: VisitorStartStatus,
    /// When the new workspace ends.
    #[schema(nullable = false)]
    #[serde(
        with = "ever_pinler_core::moment::option",
        skip_serializing_if = "Option::is_none"
    )]
    expires_at: Option<OffsetDateTime>,
}

impl VisitorStartView {
    pub(crate) const fn created(ends_at: OffsetDateTime) -> Self {
        Self {
            status: VisitorStartStatus::Created,
            expires_at: Some(ends_at),
        }
    }

    pub(crate) const fn existing() -> Self {
        Self {
            status: VisitorStartStatus::Existing,
            expires_at: None,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum VisitorStartStatus {
    /// A workspace was opened.
    Created,
    /// The browser has a session already. Nothing was created.
    Existing,
}

/// A sign-in with the account of another server.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ProviderSignInInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProviderSignInInput {
    provider: ProviderView,
    #[schema(nullable = false)]
    #[serde(rename = "callbackURL")]
    return_to: Option<String>,
    /// A sign-in error destination on the same workspace.
    #[schema(nullable = false)]
    #[serde(rename = "errorCallbackURL")]
    error_to: Option<String>,
    #[schema(nullable = false)]
    #[serde(rename = "disableRedirect")]
    disable_redirect: Option<bool>,
    /// Ever ID only. Opens the Ever ID registration form instead of its sign-in form.
    #[schema(nullable = false)]
    #[serde(rename = "additionalParams")]
    additional_params: Option<RegistrationPrompt>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistrationPrompt {
    prompt: PromptView,
}

#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = RegistrationPromptKind)]
#[serde(rename_all = "lowercase")]
pub(crate) enum PromptView {
    Create,
}

/// The account of another server to connect.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = ProviderConnectInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct ProviderConnectInput {
    provider: ProviderView,
    #[schema(nullable = false)]
    #[serde(rename = "callbackURL")]
    return_to: Option<String>,
    #[schema(nullable = false)]
    #[serde(rename = "errorCallbackURL")]
    error_to: Option<String>,
    #[schema(nullable = false)]
    #[serde(rename = "disableRedirect")]
    disable_redirect: Option<bool>,
}

/// Where the browser goes next.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = ProviderNavigation)]
pub(crate) struct NavigationView {
    url: String,
    /// Whether the answer also sends the browser there.
    redirect: bool,
}

impl NavigationView {
    pub(crate) const fn new(url: String, redirect: bool) -> Self {
        Self { url, redirect }
    }
}

/// A way somebody can sign in.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = AccountSignInMethod)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MethodView {
    /// Local method identifier.
    id: String,
    provider_id: String,
    /// Whether it may be disconnected.
    can_disconnect: bool,
}

impl MethodView {
    pub(crate) fn of(described: &Described) -> Self {
        Self {
            id: described.method.id.clone(),
            provider_id: described.method.provider.clone(),
            can_disconnect: described.may_go,
        }
    }
}

/// The method to disconnect.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = DisconnectMethodInput)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DisconnectInput {
    /// Local method identifier from `list-accounts`.
    #[schema(max_length = 128)]
    account_id: String,
}

/// The answer to something that only has to be done.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = AccountChangeDone)]
pub(crate) struct DoneView {
    status: bool,
}

impl DoneView {
    pub(crate) const fn done() -> Self {
        Self { status: true }
    }
}

/// An address with its password.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PasswordSignInInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct PasswordSignInInput {
    #[schema(format = "email")]
    email: String,
    #[schema(format = Password, write_only)]
    password: String,
    #[schema(nullable = false)]
    #[serde(rename = "callbackURL")]
    return_to: Option<String>,
    /// False ends the session when the browser closes.
    #[schema(nullable = false)]
    #[serde(rename = "rememberMe")]
    remember_me: Option<bool>,
}

/// An account to open.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = RegistrationInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct RegistrationInput {
    name: String,
    #[schema(format = "email")]
    email: String,
    /// At least 12 characters.
    #[schema(format = Password, write_only)]
    password: String,
    #[schema(nullable = false)]
    #[serde(rename = "callbackURL")]
    return_to: Option<String>,
}

/// Who signed in.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PasswordSignIn)]
pub(crate) struct PasswordSignInView {
    redirect: bool,
    /// The session, as its cookie carries it.
    token: String,
    /// Where the request asked to go.
    #[schema(nullable = false)]
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    user: PersonView,
}

/// What a registration answers, the same for an address that has an account already.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = Registration)]
pub(crate) struct RegistrationView {
    /// Always null: the session begins with the link in the mail.
    #[schema(required = true)]
    token: Option<String>,
    user: PersonView,
}

#[derive(Debug, Serialize, ToSchema)]
#[schema(as = AccountPerson)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PersonView {
    id: String,
    name: String,
    email: String,
    email_verified: bool,
    #[schema(required = true)]
    image: Option<String>,
    is_anonymous: bool,
    #[serde(with = "ever_pinler_core::moment")]
    created_at: OffsetDateTime,
    #[serde(with = "ever_pinler_core::moment")]
    updated_at: OffsetDateTime,
}

impl PasswordSignInView {
    /// With the address the request asked to go to, if it named one.
    pub(crate) fn of(token: String, return_to: Option<String>, person: &person::Model) -> Self {
        Self {
            redirect: return_to.is_some(),
            token,
            url: return_to,
            user: PersonView::of(person),
        }
    }
}

impl RegistrationView {
    pub(crate) fn of(user: PersonView) -> Self {
        Self { token: None, user }
    }
}

impl PersonView {
    pub(crate) fn of(person: &person::Model) -> Self {
        Self {
            id: person.id.to_string(),
            name: person.name.clone(),
            email: person.email.clone().unwrap_or_default(),
            email_verified: person.email_proven,
            image: person.picture.clone(),
            is_anonymous: person.kind == Kind::Visitor,
            created_at: person.created_at,
            updated_at: person.updated_at,
        }
    }

    /// Somebody who signs up with an address that has an account: a person that is made up and kept nowhere, so the
    /// answer does not tell that the address is known.
    pub(crate) fn made_up(id: Uuid, name: &str, address: &str, now: OffsetDateTime) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_owned(),
            email: address.to_owned(),
            email_verified: false,
            image: None,
            is_anonymous: false,
            created_at: now,
            updated_at: now,
        }
    }
}

/// Where to send a link that signs in.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = MailLinkInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct MailLinkInput {
    #[schema(format = "email")]
    email: String,
    #[schema(nullable = false)]
    #[serde(rename = "callbackURL")]
    return_to: Option<String>,
}

/// Where to send a link to a new password.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PasswordResetRequestInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct ResetRequestInput {
    #[schema(format = "email")]
    email: String,
    #[schema(nullable = false)]
    #[serde(rename = "redirectTo")]
    redirect_to: Option<String>,
}

/// The answer to a request for a new password, the same for an address nobody has.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = PasswordResetRequested)]
pub(crate) struct ResetRequestedView {
    status: bool,
    message: String,
}

impl ResetRequestedView {
    /// The one answer, for every address.
    pub(crate) fn sent() -> Self {
        let message = "If this email exists in our system, check your email for the reset link";
        Self {
            status: true,
            message: message.to_owned(),
        }
    }
}

/// A new password.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = PasswordResetInput)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct ResetInput {
    /// From the link in the mail.
    token: String,
    /// At least 12 characters.
    #[schema(format = Password, write_only)]
    new_password: String,
}

/// How a session ends.
#[derive(Debug, Deserialize, ToSchema)]
#[schema(as = SignOutInput)]
#[serde(deny_unknown_fields)]
pub(crate) struct SignOutInput {
    #[schema(nullable = false)]
    #[serde(rename = "callbackURL")]
    return_to: Option<String>,
    #[schema(nullable = false)]
    #[serde(rename = "disableRedirect")]
    disable_redirect: Option<bool>,
}

/// A session has ended.
#[derive(Debug, Serialize, ToSchema)]
#[schema(as = SignOut)]
pub(crate) struct SignOutView {
    success: bool,
    /// Where the other server ends its own session.
    #[schema(nullable = false)]
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[schema(nullable = false)]
    #[serde(skip_serializing_if = "Option::is_none")]
    redirect: Option<bool>,
}

impl SignOutView {
    pub(crate) const fn done() -> Self {
        Self {
            success: true,
            url: None,
            redirect: None,
        }
    }

    /// Done here, and the browser ends its session at the provider too.
    pub(crate) const fn at_provider(url: String) -> Self {
        Self {
            success: true,
            url: Some(url),
            redirect: Some(false),
        }
    }
}

/// What the link in a mail carries.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct MailLinkQuery {
    /// Good once.
    token: String,
    /// Where the browser goes afterwards.
    #[serde(rename = "callbackURL")]
    #[param(rename = "callbackURL", nullable)]
    return_to: Option<String>,
}

/// What the link to a new password carries beside its token.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct ResetLinkQuery {
    /// Where the form is.
    #[serde(rename = "callbackURL")]
    #[param(rename = "callbackURL", nullable)]
    return_to: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    /// The person of the recorded case "an empty name" (G25, `identity/password.json`): both times with milliseconds.
    #[test]
    fn a_person_has_its_times_as_the_old_api_wrote_them() {
        let at = datetime!(2026-03-02 09:33:46 UTC);
        let person = PersonView {
            id: "made-up-person-id".to_owned(),
            name: String::new(),
            email: "emptyname@example.test".to_owned(),
            email_verified: false,
            image: None,
            is_anonymous: false,
            created_at: at,
            updated_at: at,
        };
        let expected = json!({
            "id": "made-up-person-id",
            "name": "",
            "email": "emptyname@example.test",
            "emailVerified": false,
            "image": null,
            "isAnonymous": false,
            "createdAt": "2026-03-02T09:33:46.000Z",
            "updatedAt": "2026-03-02T09:33:46.000Z",
        });
        assert_eq!(serde_json::to_value(&person).expect("written"), expected);
    }
}
