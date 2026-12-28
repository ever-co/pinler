// SPDX-License-Identifier: Apache-2.0
//! Everything a server is made of beside its settings, and how it becomes routes.

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::Router;
use ever_pinler_api::{Api, ModuleRoutes, assemble};
use ever_pinler_auth::settings::{AuthSettings, DemoSettings};
use ever_pinler_auth::{CredentialProvider, Grants, Guard, GuardParts, KeySessionSeal, NoAccounts};
use ever_pinler_core::PLATFORM_VERSION;
use ever_pinler_core::clock::{Clock, SystemClock};
use ever_pinler_core::id::{IdGenerator, SystemIds};
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Workspace;
use ever_pinler_http::{AllOn, AppAddress, ModuleSwitches, Operations, OtherOrigins, RateLimits};
use ever_pinler_life_cycle::LifeCycle;
use ever_pinler_mcp::ToolServer;
use ever_pinler_metrics::Prometheus;
use ever_pinler_module_api::{Module, ModuleContext, tools_of};
use ever_pinler_plugin_host::Host;
#[cfg(feature = "test-controls")]
use ever_pinler_test_controls::TestControls;
use ever_pinler_web::{
    AppFiles, Arrivals, BootSources, DemoKey, DemoTerms, FrontDoor, KeySessions, NoArrivals, SignIn,
};
use ever_pinler_worker::Background;

use crate::config::Config;
use crate::private::Readiness;
use crate::running::StartError;
use crate::sign_in::offered;

/// A module that runs, with what it works with.
#[derive(Clone)]
pub struct ServedModule {
    /// The module.
    pub module: Arc<dyn Module>,
    /// Its context.
    pub context: ModuleContext,
}

/// What a server is made of beside its settings. The program fills it once; a test changes what it is about.
#[derive(Clone)]
pub struct ServerParts {
    /// The modules, each after the ones it needs.
    pub modules: Vec<ServedModule>,
    /// Finds out who calls.
    pub credentials: Arc<dyn CredentialProvider>,
    /// What the operator set about signing in. Absent on an installation for a single person, where nobody does.
    pub sign_in: Option<Arc<AuthSettings>>,
    /// Seals the key of a session a browser opens with a key, as the guard opens it. Absent where nobody signs in.
    pub key_sessions: Option<Arc<KeySessionSeal>>,
    /// The workspace of the one owner, on an installation for a single person. Then nobody else can sign in, and
    /// `credentials` is not asked.
    pub local_workspace: Option<Workspace>,
    /// Which modules are on.
    pub switches: Arc<dyn ModuleSwitches>,
    /// What is still on its way into the workspace of a person.
    pub arrivals: Arc<dyn Arrivals>,
    /// What runs in the background of a server with the role `worker`.
    pub background: Vec<Arc<dyn Background>>,
    /// What must be there before the server is ready.
    pub readiness: Vec<Arc<dyn Readiness>>,
    /// Takes measurements.
    pub metrics: Arc<Prometheus>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// New ids.
    pub ids: Arc<dyn IdGenerator>,
    /// The host the modules belong to. They only point at it, so the server has to keep it.
    pub host: Option<Arc<Host>>,
    /// Exports, erases, moves and fills the data of a workspace. There is one where there is a database.
    pub life: Option<Arc<LifeCycle>>,
    /// What a test may move in this server.
    #[cfg(feature = "test-controls")]
    pub controls: Option<TestControls>,
}

impl Default for ServerParts {
    /// No module, and nobody can sign in.
    fn default() -> Self {
        Self {
            modules: Vec::new(),
            credentials: Arc::new(NoAccounts),
            sign_in: None,
            key_sessions: None,
            local_workspace: None,
            switches: Arc::new(AllOn),
            arrivals: Arc::new(NoArrivals),
            background: Vec::new(),
            readiness: Vec::new(),
            metrics: Arc::new(Prometheus::new(PLATFORM_VERSION)),
            clock: Arc::new(SystemClock),
            ids: Arc::new(SystemIds),
            host: None,
            life: None,
            #[cfg(feature = "test-controls")]
            controls: None,
        }
    }
}

impl std::fmt::Debug for ServerParts {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let modules = self.modules.iter().map(|served| served.module.id());
        formatter.debug_list().entries(modules).finish()
    }
}

impl ServerParts {
    /// The API of the modules behind the guard, and the pages they write themselves.
    pub(crate) fn routes(&self, config: &Config) -> Result<(Api, Router, Guard), StartError> {
        let mut routes = Vec::new();
        let mut pages = Pages::default();
        for ServedModule { module, context } in &self.modules {
            routes.push(ModuleRoutes::of(module.as_ref(), context.clone()));
            pages.add(module.as_ref(), context.clone());
        }
        let guard = self.guard(config);
        let api = assemble(routes, &guard);
        let api = api.map_err(|problems| StartError::Parts(problems.to_string()))?;
        #[cfg(feature = "test-controls")]
        let api = self.with_probe(api, config);
        if !pages.problems.is_empty() {
            return Err(StartError::Parts(pages.problems.join("\n")));
        }
        Ok((api, pages.router, guard))
    }

    /// What answers at the address of the web app. `guard` is the one of the API, so a try at a key in the browser counts
    /// in its windows.
    pub(crate) fn front_door(
        &self,
        config: &Config,
        api: &Api,
        pages: Router,
        guard: &Guard,
    ) -> Result<FrontDoor, StartError> {
        let modules = self.modules.iter().map(|served| served.module.id());
        let local = self.local_workspace.is_some();
        let address = config.public.web.clone().filter(|_| !local);
        Ok(FrontDoor {
            files: app_files(config)?,
            pages,
            api: api.router.clone(),
            operations: Operations::of(&api.document, None),
            address: AppAddress(address),
            local_owner: None,
            key_sessions: self.key_sessions.clone().map(|seal| KeySessions {
                seal,
                clock: self.clock.clone(),
                guard: guard.clone(),
                demo: self.demo_keys(),
            }),
            boot: BootSources {
                credentials: self.credentials.clone(),
                switches: self.switches.clone(),
                arrivals: self.arrivals.clone(),
                modules: modules.collect(),
                sign_in: SignIn {
                    launch_address: local,
                    legal: config.legal.clone(),
                    ..self.sign_in.as_deref().map_or_default(offered)
                },
                demo: self.demo().map(|demo| DemoTerms {
                    reset_hours: demo.reset_hours,
                    sign_up_url: demo.sign_up_url.clone(),
                }),
                ever_apps: config.ever_apps.clone(),
            },
        })
    }

    /// The probe of the guard beside the API, where a test may move this server.
    #[cfg(feature = "test-controls")]
    fn with_probe(&self, api: Api, config: &Config) -> Api {
        if self.controls.is_none() {
            return api;
        }
        let probe = ever_pinler_test_controls::probe(&self.guard(config));
        Api {
            router: api.router.merge(probe),
            document: api.document,
        }
    }

    /// The tool server: the tools of every module, sent to the API of the same process. `guard` is the one of the API,
    /// so a key counts its requests to both against one limit.
    pub(crate) fn tool_server(&self, config: &Config, api: Router, guard: Guard) -> ToolServer {
        let modules = self.modules.iter().map(|served| served.module.as_ref());
        ToolServer {
            api,
            tools: modules.flat_map(|module| tools_of(module).0).collect(),
            provider: self.credentials.clone(),
            guard,
            switches: self.switches.clone(),
            origins: config.tool_origins.clone(),
        }
    }

    /// The key of each role of the public demo, for the door that opens a role in a browser. None without a demo.
    fn demo_keys(&self) -> Vec<DemoKey> {
        let keys = self.demo().into_iter().flat_map(DemoSettings::role_keys);
        keys.map(|(role, key)| DemoKey {
            role: role.id.to_owned(),
            key,
        })
        .collect()
    }

    /// What the operator set about the public demo. None: this server is no demo.
    fn demo(&self) -> Option<&DemoSettings> {
        self.sign_in.as_ref().and_then(|set| set.demo.as_ref())
    }

    fn guard(&self, config: &Config) -> Guard {
        let modules = || self.modules.iter().map(|served| &served.module);
        let scopes = modules().flat_map(|module| module.scopes());
        let permissions = modules().flat_map(|module| module.permissions());
        let no_other = self
            .local_workspace
            .as_ref()
            .map(|_| OtherOrigins::new(Vec::new()));
        let parts = GuardParts {
            provider: self.credentials.clone(),
            grants: Grants::new(scopes.collect(), permissions.collect()),
            switches: self.switches.clone(),
            limits: RateLimits::new(config.limits.clone(), self.clock.clone()),
            origins: no_other.unwrap_or_else(|| config.origins.clone()),
            demo: self.demo().is_some(),
            body_bytes: config.body_bytes,
        };
        Guard::for_app(parts, AppAddress(config.public.web.clone()))
    }
}

/// The pages the modules write themselves. The web app has every other address.
#[derive(Default)]
struct Pages {
    router: Router,
    owners: BTreeMap<String, ModuleId>,
    problems: Vec<String>,
}

impl Pages {
    fn add(&mut self, module: &dyn Module, context: ModuleContext) {
        let pages = module.pages();
        let id = module.id();
        let mut free = true;
        for path in pages.paths() {
            if let Some(owner) = self.owners.insert(path.clone(), id.clone()) {
                let problem = format!("{id}: the page {path} belongs to {owner}");
                self.problems.push(problem);
                free = false;
            }
        }
        if free {
            let router = std::mem::take(&mut self.router);
            self.router = router.merge(pages.into_router().with_state(context));
        }
    }
}

/// The built app. Absent when there is none beside the program and the operator named no folder.
fn app_files(config: &Config) -> Result<Option<AppFiles>, StartError> {
    let set = config.web_folder.clone();
    let beside = || Some(std::env::current_exe().ok()?.parent()?.join("web"));
    let Some(folder) = set.clone().or_else(beside) else {
        return Ok(None);
    };
    match AppFiles::open(&folder) {
        Ok(files) => Ok(Some(files)),
        Err(missing) if set.is_some() => Err(StartError::Web(missing.to_string())),
        Err(missing) => {
            tracing::warn!("the web app is not served: {missing}");
            Ok(None)
        }
    }
}
