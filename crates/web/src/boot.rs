// SPDX-License-Identifier: Apache-2.0
//! What the app knows about this browser before its first screen.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::http::header::SET_COOKIE;
use axum::http::request::Parts;
use axum::http::{HeaderName, HeaderValue};
use axum::response::AppendHeaders;
use ever_pinler_auth::native::InOwnWorkspace;
use ever_pinler_auth::{CredentialProvider, NOT_A_MEMBER};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::{ModuleId, WorkspaceName};
use ever_pinler_core::principal::{Caller, Principal, Role};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, ModuleSwitches, cookie};
use serde::Serialize;
use time::OffsetDateTime;
use time::serde::rfc3339;
use url::Url;

use crate::session::NO_WORKSPACE;

/// Knows whether the work a person did before they signed in is still on its way into their workspace.
#[async_trait]
pub trait Arrivals: Send + Sync {
    /// Whether it is.
    async fn awaits(&self, workspace: WorkspaceId) -> ApiResult<bool>;
}

/// Nothing is ever on its way, as where nobody starts without an account.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoArrivals;

#[async_trait]
impl Arrivals for NoArrivals {
    async fn awaits(&self, _: WorkspaceId) -> ApiResult<bool> {
        Ok(false)
    }
}

/// Where the boot document comes from.
#[derive(Clone)]
pub struct BootSources {
    /// Finds out who is signed in.
    pub credentials: Arc<dyn CredentialProvider>,
    /// Which modules are on.
    pub switches: Arc<dyn ModuleSwitches>,
    /// What is still on its way into the workspace of a person.
    pub arrivals: Arc<dyn Arrivals>,
    /// The modules of this server.
    pub modules: Vec<ModuleId>,
    /// How somebody signs in.
    pub sign_in: SignIn,
    /// What a role of the public demo is told about it. None: this installation is no demo.
    pub demo: Option<DemoTerms>,
    /// The other Ever apps this installation links to, by their id. None: the app shows no launcher of them.
    pub ever_apps: BTreeMap<String, Url>,
}

/// The document itself. It is read by scripts, so no key is ever in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Boot {
    session: Session,
    /// The workspace the page is opened in. The page names it with every call, so that a call after another tab chose
    /// another one is refused.
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace: Option<WorkspaceName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    member: Option<Member>,
    #[serde(skip_serializing_if = "Option::is_none")]
    visitor: Option<Visitor>,
    /// This person tries a role of the public demo.
    #[serde(skip_serializing_if = "Option::is_none")]
    demo: Option<Demo>,
    /// What this person did without an account is still being moved into their workspace.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    moving_in: bool,
    sign_in: SignIn,
    source_offer: bool,
    modules: Vec<ModuleId>,
    /// Those an owner of the workspace can switch on. A module the operator left out is in neither list.
    modules_off: Vec<ModuleId>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    ever_apps: BTreeMap<String, Url>,
    #[serde(skip_serializing_if = "Panel::is_empty")]
    panel: Panel,
}

/// The cookie that keeps where the side panel of the frame stands.
const PANEL_PLACE: &str = "pinler_panel";
/// The cookie that keeps how wide the side panel is, in CSS pixels.
const PANEL_WIDTH: &str = "pinler_panel_width";
const PANEL_PLACES: [&str; 4] = ["closed", "left", "right", "full"];
const PANEL_WIDTHS: std::ops::RangeInclusive<u16> = 320..=640;

/// Where this browser keeps the side panel of the frame, so the first frame has it there. A value that is none is
/// left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
struct Panel {
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<u16>,
}

impl Panel {
    fn of(parts: &Parts) -> Self {
        let place = cookie(&parts.headers, PANEL_PLACE);
        let place = place.and_then(|sent| PANEL_PLACES.into_iter().find(|place| *place == sent));
        let width = cookie(&parts.headers, PANEL_WIDTH).and_then(|sent| sent.parse().ok());
        let width = width.filter(|width| PANEL_WIDTHS.contains(width));
        Self { place, width }
    }

    const fn is_empty(&self) -> bool {
        self.place.is_none() && self.width.is_none()
    }
}

/// The document, and whether this person left the workspace their browser still names. They are in their own again then,
/// and the browser has to forget the other one: with it every later call is refused.
pub(crate) struct Told {
    pub(crate) boot: Boot,
    choice_ended: bool,
}

impl Told {
    /// The cookie that makes the browser forget, where it has to.
    pub(crate) fn forgotten(&self) -> AppendHeaders<Option<(HeaderName, HeaderValue)>> {
        AppendHeaders(self.choice_ended.then_some((SET_COOKIE, NO_WORKSPACE)))
    }
}

/// The public demo, as somebody in it is told about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoTerms {
    /// The hours between two resets of its data.
    pub reset_hours: u32,
    /// The https address where a person makes an account of their own.
    pub sign_up_url: String,
}

/// The ways to sign in that this installation offers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    /// With an account.
    pub methods: Methods,
    /// Through the address the program writes when it starts.
    pub launch_address: bool,
    /// What a person agrees to.
    pub legal: Legal,
    /// The roles of the public demo.
    pub demo_roles: Vec<DemoRole>,
}

/// The ways to sign in with an account.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Methods {
    /// With Ever ID.
    pub ever_id: bool,
    /// With an email address and a password.
    pub email_password: bool,
    /// With a link in an email.
    pub magic_link: bool,
    /// With an account somewhere else, by the name of the provider.
    pub social: Vec<String>,
}

/// The pages of the operator the sign-in screen links to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Legal {
    /// The terms of service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terms: Option<Url>,
    /// The privacy policy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy: Option<Url>,
}

/// A role somebody can try in the public demo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemoRole {
    /// Its id.
    pub id: String,
    /// What a person reads.
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Session {
    None,
    Key,
    Account,
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Member {
    role: Role,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Visitor {
    #[serde(with = "rfc3339")]
    expires_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Demo {
    /// What a person reads as the name of the role.
    role: String,
    reset_hours: u32,
    sign_up_url: String,
}

impl BootSources {
    /// What the browser that sent this request is told. Fails only when nobody can say who is signed in.
    pub(crate) async fn read(&self, parts: &Parts, source_offer: bool) -> ApiResult<Told> {
        let (caller, choice_ended) = match self.caller(parts).await {
            Err(problem) if problem.code == NOT_A_MEMBER => {
                let mut parts = parts.clone();
                parts.extensions.insert(InOwnWorkspace);
                (self.caller(&parts).await?, true)
            }
            found => (found?, false),
        };
        let (modules, modules_off) = self.by_switch(caller.as_ref()).await?;
        let boot = Boot {
            session: caller.as_ref().map_or(Session::None, session),
            workspace: caller.as_ref().map(|caller| caller.workspace.name.clone()),
            member: caller.as_ref().and_then(member),
            visitor: caller.as_ref().and_then(visitor),
            demo: caller.as_ref().and_then(|caller| self.demo_of(caller)),
            moving_in: self.moving_in(caller.as_ref()).await?,
            sign_in: self.sign_in.clone(),
            source_offer,
            modules,
            modules_off,
            ever_apps: self.ever_apps.clone(),
            panel: Panel::of(parts),
        };
        Ok(Told { boot, choice_ended })
    }

    /// Who is signed in with this browser, or nobody.
    async fn caller(&self, parts: &Parts) -> Result<Option<Principal>, Problem> {
        let found = self.credentials.resolve(parts, &CredentialNeed::Optional);
        match found.await {
            Err(problem) if problem.status == 401 => Ok(None),
            found => found,
        }
    }

    /// The demo a caller tries. An operator who opens a demo with a key of their own is not in it.
    fn demo_of(&self, caller: &Principal) -> Option<Demo> {
        let Caller::DemoRole { id } = &caller.caller else {
            return None;
        };
        let role = self.sign_in.demo_roles.iter().find(|role| &role.id == id)?;
        let terms = self.demo.as_ref()?;
        Some(Demo {
            role: role.label.clone(),
            reset_hours: terms.reset_hours,
            sign_up_url: terms.sign_up_url.clone(),
        })
    }

    /// Only a person with an account takes over what they did before.
    async fn moving_in(&self, caller: Option<&Principal>) -> ApiResult<bool> {
        let account = caller.filter(|caller| matches!(caller.caller, Caller::Account(_)));
        match account {
            Some(account) => self.arrivals.awaits(account.workspace.id).await,
            None => Ok(false),
        }
    }

    /// The modules that are on, and those that are off in the workspace of the caller.
    async fn by_switch(
        &self,
        caller: Option<&Principal>,
    ) -> ApiResult<(Vec<ModuleId>, Vec<ModuleId>)> {
        let scope = caller.map(TenantScope::of);
        let (mut on, mut off) = (Vec::new(), Vec::new());
        for module in &self.modules {
            if self.switches.is_on(module, scope.as_ref()).await? {
                on.push(module.clone());
            } else if scope.is_some() {
                off.push(module.clone());
            }
        }
        Ok((on, off))
    }
}

impl std::fmt::Debug for BootSources {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_list().entries(&self.modules).finish()
    }
}

const fn session(caller: &Principal) -> Session {
    match caller.caller {
        Caller::LocalOwner => Session::Local,
        Caller::Account(_) | Caller::Visitor { .. } => Session::Account,
        Caller::OperatorKey | Caller::IntegrationKey { .. } | Caller::DemoRole { .. } => {
            Session::Key
        }
        Caller::PublicLink { .. } | Caller::Assistant { .. } => Session::None,
    }
}

fn member(caller: &Principal) -> Option<Member> {
    caller.role().map(|role| Member { role })
}

const fn visitor(caller: &Principal) -> Option<Visitor> {
    match caller.caller {
        Caller::Visitor {
            expires_at: Some(expires_at),
            ..
        } => Some(Visitor { expires_at }),
        _ => None,
    }
}
