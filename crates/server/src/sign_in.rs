// SPDX-License-Identifier: Apache-2.0
//! Who can sign in at a server that is not for one person only: what the operator set, and who knows the people, their
//! sessions and their keys.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use ever_pinler_auth::native::{
    KeyBook, Keys, LinkBook, NativeParts, NativeSignIn, SessionCheck, WorkspaceChoice,
};
use ever_pinler_auth::settings::{
    AuthSettings, DemoSettings, Installation, SignInMethods, WebSessionKey,
};
use ever_pinler_auth::{CredentialProvider, KEY_SESSION_LIFETIME, KeySessionSeal};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, Contract, Nothing};
use ever_pinler_core::env::{Env, Source};
use ever_pinler_core::id::{CallId, KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::{ModuleId, PartId, WorkspaceName};
use ever_pinler_core::principal::{Role, Workspace, WorkspaceKind};
use ever_pinler_http::{each_operation, policy_of};
use ever_pinler_identity_api::{
    EndedKeySession, People, PersonCard, Session, SessionDigest, Sessions, WorkspaceOwner,
};
use ever_pinler_module_api::{Unavailable, Workspaces};
use ever_pinler_plugin_host::Host;
use ever_pinler_public_links_api::PublicLinks;
use ever_pinler_web::{DemoRole, Methods, SignIn};
use ever_pinler_workspaces_api::{
    IntegrationKey, IntegrationKeys, KeyDigest, Member, Membership, Memberships, PersonWorkspace,
};
use time::OffsetDateTime;
use utoipa::openapi::OpenApi;

use crate::config::Profile;
use crate::parts::{ServedModule, ServerParts};
use crate::product::{no_database, refused};
use crate::running::StartError;

/// How long the start waits for a module to say which links it opens.
const LINKS_WAIT: time::Duration = time::Duration::seconds(10);

const NO_RANDOM_BYTES: &str =
    "This computer gives no random bytes, so no session can be kept safe.";

/// What the operator set about signing in, read before anything else of a server starts.
pub(crate) struct SignInChoices {
    settings: AuthSettings,
    key_sessions: WebSessionKey,
}

impl SignInChoices {
    /// Reads them. Nothing on an installation for one person: the program signs its owner in and asks for no key.
    pub(crate) fn read<S: Source>(
        env: &Env<S>,
        profile: Profile,
    ) -> Result<Option<Self>, StartError> {
        let Some(installation) = installation(profile, cfg!(debug_assertions)) else {
            return Ok(None);
        };
        let source = env.source();
        Ok(Some(Self {
            settings: AuthSettings::read(source, installation).map_err(refused)?,
            key_sessions: WebSessionKey::read(source, installation).map_err(refused)?,
        }))
    }

    /// Whether the operator turned the demo on.
    pub(crate) const fn is_demo(&self) -> bool {
        self.settings.demo.is_some()
    }

    /// The names of the workspaces of the demo, when the operator turned it on.
    pub(crate) fn demo_workspaces(&self) -> Vec<WorkspaceName> {
        let named = self.settings.named_workspaces().into_iter();
        let of_demo = named.filter(|one| one.kind == WorkspaceKind::Demo);
        of_demo.map(|one| one.name).collect()
    }
}

/// The rules the settings are read by. A build of a developer asks for less than one an operator runs.
const fn installation(profile: Profile, is_development: bool) -> Option<Installation> {
    match profile {
        Profile::Desktop => None,
        Profile::Hosted => Some(Installation::Hosted),
        Profile::SelfHost if is_development => Some(Installation::Development),
        Profile::SelfHost => Some(Installation::SelfHosted),
    }
}

/// What accounts and keys are looked up with.
pub(crate) struct Accounts<'a> {
    pub host: &'a Host,
    pub workspaces: &'a dyn Workspaces,
    pub parts: &'a ServerParts,
}

/// Who finds out who calls, what the operator set, and the seal of the sessions a browser opens with a key.
type Opened = (
    Arc<dyn CredentialProvider>,
    Option<Arc<AuthSettings>>,
    Option<Arc<KeySessionSeal>>,
);

impl Accounts<'_> {
    /// Makes sure that every workspace the operator named is there, and finds who knows the people. Without choices,
    /// as on the desktop, whoever the parts let in stays.
    pub(crate) async fn open(&self, choices: Option<SignInChoices>) -> Result<Opened, StartError> {
        let Some(SignInChoices {
            settings,
            key_sessions,
        }) = choices
        else {
            return Ok((self.parts.credentials.clone(), None, None));
        };
        for note in &settings.notes {
            tracing::warn!("{note}");
        }
        let book = KeyBook::of(&settings, &self.named(&settings).await?).map_err(refused)?;
        let seal = KeySessionSeal::new(&key_sessions).ok_or_else(|| refused(NO_RANDOM_BYTES))?;
        let seal = Arc::new(seal);
        let keys = self.service::<dyn IntegrationKeys>(|| Arc::new(Nobody));
        let people = self.service::<dyn People>(|| Arc::new(Nobody));
        let sessions = self.service::<dyn Sessions>(|| Arc::new(KeySessionsOnly::default()));
        let members = self.service::<dyn Memberships>(|| Arc::new(Nobody));
        let provider = NativeSignIn::new(NativeParts {
            keys: Keys::new(book, keys.await?, people.await?),
            sessions: SessionCheck::new(&settings, sessions.await?),
            workspaces: WorkspaceChoice::new(members.await?),
            links: self.links().await?,
            seal: seal.clone(),
            clock: self.parts.clock.clone(),
            ids: self.parts.ids.clone(),
        });
        Ok((Arc::new(provider), Some(Arc::new(settings)), Some(seal)))
    }

    /// The workspaces the settings name. One that is there keeps its id and its data.
    async fn named(&self, settings: &AuthSettings) -> Result<Vec<Workspace>, StartError> {
        let mut found = Vec::new();
        for one in settings.named_workspaces() {
            let workspace = self.workspaces.ensure(&one.name, one.kind).await;
            found.push(workspace.map_err(no_database)?);
        }
        Ok(found)
    }

    /// The modules that hand out links, each with the kinds it opens.
    async fn links(&self) -> Result<LinkBook, StartError> {
        let modules = self.host.contributions::<dyn PublicLinks>();
        let deadline = self.parts.clock.now() + LINKS_WAIT;
        let call = Call::new(CallId::new(self.parts.ids.as_ref()), deadline);
        let asked = LinkBook::of(modules, &call).await;
        let asked =
            asked.map_err(|error| refused(format!("the kinds of public links: {}", error.log)))?;
        let book = asked.map_err(refused)?;
        let modules = self
            .parts
            .modules
            .iter()
            .map(|ServedModule { module, .. }| {
                let (_, document, _) = module.router().into_parts();
                (module.id(), document)
            });
        let strays = stray_links(&book, &modules.collect::<Vec<_>>());
        if !strays.is_empty() {
            return Err(refused(strays.join("\n")));
        }
        Ok(book)
    }

    /// The service a module of this installation offers, or the one that knows nobody when the operator left it out.
    async fn service<C: Contract + ?Sized>(
        &self,
        nobody: fn() -> Arc<C>,
    ) -> Result<Arc<C>, StartError> {
        match self.host.service::<C>().await {
            Ok(found) => Ok(found),
            Err(Unavailable::NotInstalled) => Ok(nobody()),
            Err(why) => Err(refused(format!("{}: {why}", C::CONTRACT))),
        }
    }
}

/// The routes for links of a kind that their module does not open. A module would read callers that another module let
/// in.
fn stray_links(book: &LinkBook, modules: &[(ModuleId, OpenApi)]) -> Vec<String> {
    let mut strays = Vec::new();
    for (module, document) in modules {
        for (method, path, operation) in each_operation(document) {
            let need = policy_of(operation).map(|policy| policy.access.credential);
            let Some(CredentialNeed::PublicLink(kind)) = need else {
                continue;
            };
            if book.opener(&kind) != Some(&PartId::from(module.clone())) {
                strays.push(format!(
                    "{module}: {method} {path} reads links of the kind {kind}, which {module} does not open"
                ));
            }
        }
    }
    strays
}

/// Stands for the modules that know people and their keys where they are not installed: nobody has an account there, and
/// the keys of the operator open their workspaces all the same.
struct Nobody;

/// Stands for the module that knows sessions where it is not installed. A key of the operator still opens its workspace
/// in a browser there, and whoever signed out of that is remembered here, until the server stops.
#[derive(Default)]
struct KeySessionsOnly(Mutex<BTreeMap<SessionDigest, OffsetDateTime>>);

#[async_trait]
impl Sessions for KeySessionsOnly {
    async fn find(&self, _: &Call, _: SessionDigest) -> Answer<Option<Session>> {
        Ok(None)
    }

    /// Forgets those whose cookies ended before this session began: they open nothing any more.
    async fn end_key_session(&self, _: &Call, ended: EndedKeySession) -> Answer<Nothing> {
        let began = ended.ends_at - KEY_SESSION_LIFETIME;
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        known.retain(|_, ends_at| *ends_at > began);
        known.insert(ended.digest, ended.ends_at);
        Ok(Nothing {})
    }

    async fn key_session_has_ended(&self, _: &Call, digest: SessionDigest) -> Answer<bool> {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(known.contains_key(&digest))
    }
}

#[async_trait]
impl People for Nobody {
    async fn find(&self, _: &Call, _: Vec<PersonId>) -> Answer<Vec<PersonCard>> {
        Ok(Vec::new())
    }

    async fn owners_of(&self, _: &Call, _: Vec<WorkspaceId>) -> Answer<Vec<WorkspaceOwner>> {
        Ok(Vec::new())
    }
}

#[async_trait]
impl IntegrationKeys for Nobody {
    async fn find(&self, _: &Call, _: KeyDigest) -> Answer<Option<IntegrationKey>> {
        Ok(None)
    }

    async fn approves_for(&self, _: &Call, _: KeyId) -> Answer<Option<PersonId>> {
        Ok(None)
    }
}

#[async_trait]
impl Memberships for Nobody {
    async fn role(&self, _: &Call, _: Membership) -> Answer<Option<Role>> {
        Ok(None)
    }

    async fn workspaces_of(&self, _: &Call, _: PersonId) -> Answer<Vec<PersonWorkspace>> {
        Ok(Vec::new())
    }

    async fn people_of(&self, _: &Call, _: WorkspaceId) -> Answer<Vec<Member>> {
        Ok(Vec::new())
    }
}

/// What the sign-in page shows of these settings.
pub(crate) fn offered(settings: &AuthSettings) -> SignIn {
    let demo_roles = settings.demo.iter().flat_map(DemoSettings::role_keys);
    let demo_roles = demo_roles.map(|(role, _)| DemoRole {
        id: role.id.to_owned(),
        label: role.label.to_owned(),
    });
    SignIn {
        methods: methods(&settings.methods),
        demo_roles: demo_roles.collect(),
        ..SignIn::default()
    }
}

fn methods(set: &SignInMethods) -> Methods {
    let social = set.social.iter().map(|provider| provider.id().to_owned());
    Methods {
        ever_id: set.ever_id,
        email_password: set.email_password,
        magic_link: set.magic_link,
        social: social.collect(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use ever_pinler_core::access::AccessRule;
    use ever_pinler_core::name::LinkKind;
    use ever_pinler_http::{ModuleRouter, OperationPolicy, routes};
    use ever_pinler_plugin_api::tool::ToolPolicy;
    use ever_pinler_public_links_api::testing::FakeLinks;

    use super::*;

    fn read(pairs: &[(&str, &str)], profile: Profile) -> Result<Option<SignInChoices>, StartError> {
        let pairs = pairs.iter();
        let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
        let values: HashMap<String, String> = pairs.collect();
        SignInChoices::read(&Env::from_source(values), profile)
    }

    #[test]
    fn a_server_of_an_operator_asks_for_more_than_a_build_of_a_developer() {
        for (profile, is_development, expected) in [
            (Profile::Hosted, true, Some(Installation::Hosted)),
            (Profile::Hosted, false, Some(Installation::Hosted)),
            (Profile::SelfHost, true, Some(Installation::Development)),
            (Profile::SelfHost, false, Some(Installation::SelfHosted)),
            (Profile::Desktop, true, None),
            (Profile::Desktop, false, None),
        ] {
            assert_eq!(installation(profile, is_development), expected);
        }
    }

    #[test]
    fn a_setting_that_makes_no_sense_is_named_and_not_shown() {
        let keys = ("PINLER_API_KEYS", r#"{"acme":"too-short"}"#);
        let refused = read(&[keys], Profile::SelfHost).err().expect("a refusal");
        let refused = refused.to_string();
        assert!(refused.starts_with("PINLER_API_KEYS: "), "{refused}");
        assert!(!refused.contains("too-short"), "{refused}");

        let key = "k".repeat(43);
        let keys = format!(r#"{{"acme":"{key}"}}"#);
        let keys = [("PINLER_API_KEYS", keys.as_str())];
        let hosted = read(&keys, Profile::Hosted).err().expect("a refusal");
        let hosted = hosted.to_string();
        assert!(hosted.starts_with("PINLER_WEB_SESSION_SECRET: "));
        assert!(read(&[], Profile::Desktop).expect("no settings").is_none());
    }

    /// Reads a report by a link.
    #[utoipa::path(get, path = "/v1/reports/shared", operation_id = "readSharedReport")]
    async fn read_shared_report() {}

    /// The document of a module with one route for links of the kind `report`.
    fn reading_reports() -> OpenApi {
        let rule = AccessRule::link(LinkKind::from_static("report"));
        let policy = OperationPolicy::new(rule, ToolPolicy::exempt("A link is for people."));
        let router: ModuleRouter<()> =
            ModuleRouter::new().route(routes!(read_shared_report), policy);
        router.into_parts().1
    }

    #[tokio::test]
    async fn a_route_reads_only_the_links_its_own_module_opens() {
        let reports: Arc<dyn PublicLinks> = Arc::new(FakeLinks::new(
            LinkKind::from_static("report"),
            "Not found.",
        ));
        let opener = PartId::from(ModuleId::from_static("reports"));
        let call = Call::new(CallId(uuid::Uuid::nil()), time::OffsetDateTime::UNIX_EPOCH);
        let book = LinkBook::of(vec![(opener, reports)], &call).await;
        let book = book.expect("an answer").expect("one module a kind");
        let own = [(ModuleId::from_static("reports"), reading_reports())];
        assert_eq!(stray_links(&book, &own), Vec::<String>::new());
        let other = [(ModuleId::from_static("badges"), reading_reports())];
        assert_eq!(
            stray_links(&book, &other),
            [
                "badges: GET /v1/reports/shared reads links of the kind report, which badges does not open"
            ]
        );
    }

    #[test]
    fn the_sign_in_page_shows_what_is_set() {
        let secret = "made-up-secret-of-at-least-32-characters";
        let set = [
            ("PINLER_AUTH_URL", "http://localhost:4311"),
            ("PINLER_AUTH_SECRET", secret),
            ("PINLER_AUTH_GITHUB_CLIENT_ID", "made-up"),
            ("PINLER_AUTH_GITHUB_CLIENT_SECRET", "made-up"),
            ("PINLER_DEMO", "true"),
            ("PINLER_DEMO_SECRET", secret),
        ];
        let choices = read(&set, Profile::SelfHost).expect("sound settings");
        let shown = offered(&choices.expect("settings").settings);
        assert_eq!(shown.methods.social, ["github"]);
        assert!(!shown.methods.email_password);
        let roles: Vec<&str> = shown
            .demo_roles
            .iter()
            .map(|one| one.label.as_str())
            .collect();
        assert_eq!(roles, ["Marketing lead", "Agency strategist", "Founder"]);
    }
}
