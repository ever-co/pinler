// SPDX-License-Identifier: Apache-2.0
//! Start and stop.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::{Extension, Router};
use ever_pinler_api::Api;
use ever_pinler_auth::LocalOwner;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::Operations;
use ever_pinler_module_api::{AgentTools, AgentToolsSlot};
use ever_pinler_plugin_host::Host;
use ever_pinler_web::FrontDoor;
use ever_pinler_worker::{CancellationToken, Worker};
use tokio::net::TcpListener;
use tokio::task::JoinSet;

use crate::config::{Address, Config};
use crate::connections::{PATIENCE, serve};
use crate::local::{
    FolderError, LAUNCH, Launches, RunningServer, from_this_computer, launches, only_here,
};
use crate::parts::ServerParts;
use crate::private::{self, Private};
use crate::requests::{Watch, watched};
use crate::role::Role;
use crate::surface::{self, Surface, Surfaces};

/// Why a server did not start. Each sentence says what to change.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StartError {
    /// Somebody else has the port.
    #[error("Port {port} is used by another program. Choose another one with {setting}.")]
    PortTaken {
        /// The port.
        port: u16,
        /// The setting that holds it.
        setting: &'static str,
    },
    /// The address is not one of this computer, or the system does not allow it.
    #[error("The server cannot listen at {address}, which {setting} belongs to: {reason}.")]
    Listen {
        /// The address.
        address: String,
        /// The setting that holds its port.
        setting: &'static str,
        /// What the system says.
        reason: String,
    },
    /// Another computer could reach an installation that knows no password.
    #[error(
        "With the profile desktop Pinler listens at 127.0.0.1 only, not at {host}. Use the profile selfhost for a server \
         others can reach."
    )]
    NotLocal {
        /// The address somebody asked for.
        host: String,
    },
    /// There is no place for the files of an installation on a computer.
    #[error("PINLER_DATA_DIR must name the folder where Pinler keeps its files.")]
    NoFolder,
    /// That place cannot be used.
    #[error(transparent)]
    Folder(#[from] FolderError),
    /// The folder of the web app holds no web app.
    #[error("PINLER_WEB_DIR is not the folder of the web app: {0}.")]
    Web(String),
    /// The database cannot be used.
    #[error("The server cannot use its database: {0}.")]
    Database(String),
    /// The modules and plugins do not fit together, or a setting of theirs is wrong.
    #[error("{0}")]
    Parts(String),
}

/// A server that runs. It ends when this value does.
#[derive(Debug)]
pub struct Running {
    addresses: BTreeMap<Role, SocketAddr>,
    private: Option<SocketAddr>,
    listeners: JoinSet<()>,
    worker: Worker,
    stopping: CancellationToken,
    config: Config,
    note: Option<RunningServer>,
    _host: Option<Arc<Host>>,
    _agents: KeptTools,
}

/// The tools the slot on every request of the API points to. They go when the server stops.
struct KeptTools {
    _tools: Arc<dyn AgentTools>,
}

impl std::fmt::Debug for KeptTools {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("KeptTools")
    }
}

/// A listener that is bound, and what it will answer.
struct Bound {
    listener: TcpListener,
    router: Router,
}

/// Starts a server. When this returns, every address answers.
pub async fn start(config: &Config, mut parts: ServerParts) -> Result<Running, StartError> {
    let stopping = CancellationToken::new();
    let local = local_installation(config, &mut parts)?;
    let watch = Watch {
        client_address: config.client_address.clone(),
        metrics: parts.metrics.clone(),
        ids: parts.ids.clone(),
    };
    let (addresses, mut bound, agents) =
        public_listeners(config, &parts, local.as_ref(), &watch).await?;
    let for_one_person = local.is_some();
    let app = addresses.get(&Role::Web).copied();
    let note = local.zip(app).map(|(local, app)| local.note(app));
    if let Some((folder, note)) = config.data_folder.as_ref().zip(note.as_ref()) {
        folder.note(note)?;
    }
    let private = private_listener(config, &parts, &stopping, for_one_person).await?;
    let private_address = private.as_ref().and_then(address_of);
    bound.extend(private);

    let mut listeners = JoinSet::new();
    for Bound { listener, router } in bound {
        let router = watched(router, watch.clone());
        listeners.spawn(serve(listener, router, stopping.clone(), PATIENCE));
    }
    let mut background = parts.background;
    if !config.roles.has(Role::Worker) {
        background.clear();
    }
    tracing::info!(roles = %config.roles, ?addresses, "the server runs");
    for advice in config.advice() {
        tracing::warn!("{advice}");
    }
    Ok(Running {
        addresses,
        private: private_address,
        listeners,
        worker: Worker::start(background, &stopping),
        stopping,
        config: config.clone(),
        note,
        _host: parts.host,
        _agents: KeptTools { _tools: agents },
    })
}

/// Runs a server until `stop` ends, then stops it. False when something had to be broken off.
pub async fn run(
    config: &Config,
    parts: ServerParts,
    stop: impl Future<Output = ()>,
) -> Result<bool, StartError> {
    let server = start(config, parts).await?;
    stop.await;
    Ok(server.stop().await)
}

/// What an installation for one person has beside the rest.
struct LocalInstallation {
    owner: Arc<LocalOwner>,
    key: Secret,
    server_id: String,
}

impl LocalInstallation {
    fn launches(&self) -> Launches {
        Launches {
            owner: self.owner.clone(),
            key: self.key.clone(),
            server_id: self.server_id.clone(),
        }
    }

    fn note(self, address: SocketAddr) -> RunningServer {
        RunningServer {
            address,
            process_id: std::process::id(),
            server_id: self.server_id,
        }
    }
}

/// Makes its owner the only one who can sign in.
fn local_installation(
    config: &Config,
    parts: &mut ServerParts,
) -> Result<Option<LocalInstallation>, StartError> {
    let Some(workspace) = parts.local_workspace.clone() else {
        return Ok(None);
    };
    only_here(&config.listen)?;
    let folder = config.data_folder.as_ref().ok_or(StartError::NoFolder)?;
    let owner = Arc::new(LocalOwner::new(workspace, parts.clock.clone()));
    parts.credentials = owner.clone();
    Ok(Some(LocalInstallation {
        owner,
        key: folder.access_key()?,
        server_id: parts.ids.next().to_string(),
    }))
}

impl Running {
    /// Where a role answers, when this server has it.
    #[must_use]
    pub fn address(&self, role: Role) -> Option<SocketAddr> {
        self.addresses.get(&role).copied()
    }

    /// Where the measurements and the readiness are.
    #[must_use]
    pub const fn private_address(&self) -> Option<SocketAddr> {
        self.private
    }

    /// Takes no new request, finishes what is running, and ends. False when something took too long and was broken off.
    pub async fn stop(mut self) -> bool {
        tracing::info!("the server stops");
        self.stopping.cancel();
        let patience = self.config.stop_within;
        let answered = async { while self.listeners.join_next().await.is_some() {} };
        let answered = tokio::time::timeout(patience, answered);
        let (answered, worked) = tokio::join!(answered, self.worker.stop(patience));
        if let Some((folder, note)) = self.config.data_folder.as_ref().zip(self.note.as_ref()) {
            folder.forget(note);
        }
        answered.is_ok() && worked
    }
}

/// The addresses in use, a listener for each with the parts that share it, and the tools the API calls for its modules.
type Listeners = (BTreeMap<Role, SocketAddr>, Vec<Bound>, Arc<dyn AgentTools>);

/// One listener for every address that is in use, with the parts that share it.
async fn public_listeners(
    config: &Config,
    parts: &ServerParts,
    local: Option<&LocalInstallation>,
    watch: &Watch,
) -> Result<Listeners, StartError> {
    let (api, pages, guard) = parts.routes(config)?;
    launch_is_free(&api)?;
    // The chat calls the tools of the tool server, which calls the API: the slot is filled once both stand, and holds
    // the tools weakly, so the running server keeps them and nothing is left when it stops.
    let slot = AgentToolsSlot::default();
    let api = Api {
        router: api.router.layer(Extension(slot.clone())),
        document: api.document,
    };
    let door = FrontDoor {
        local_owner: local.map(|local| local.owner.clone()),
        ..parts.front_door(config, &api, pages, &guard)?
    };
    let calls = watched(api.router.clone(), watch.clone());
    let tool_server = parts.tool_server(config, calls, guard);
    let agents: Arc<dyn AgentTools> = Arc::new(tool_server.clone());
    slot.fill(&agents);
    let tools = tool_server.router();
    let surfaces = Arc::new(Surfaces {
        api: api.router,
        web: door.into_router(),
        mcp: tools,
    });
    let mut addresses = BTreeMap::new();
    let mut bound = Vec::new();
    for (address, roles) in shared_addresses(config) {
        let listener = bind(address).await?;
        let parts: BTreeSet<Surface> = roles.iter().map(|(_, surface)| *surface).collect();
        let mut router = surface::router(&parts, &surfaces, &config.public);
        if let Some(local) = local {
            let port = listener.local_addr().map_or(address.port, |at| at.port());
            if parts.contains(&Surface::Web) {
                router = launches(router, local.launches());
            }
            router = from_this_computer(router, port);
        }
        let here = Bound { listener, router };
        let at = address_of(&here);
        addresses.extend(roles.iter().filter_map(|(role, _)| Some((*role, at?))));
        bound.push(here);
    }
    Ok((addresses, bound, agents))
}

/// The launch of the app on a desktop stands before every route of its listener, so an operation at its address would
/// never be answered there. Every installation refuses one, so a module learns it before it reaches a desktop.
fn launch_is_free(api: &Api) -> Result<(), StartError> {
    let operations = Operations::of(&api.document, None);
    let Some(taken) = operations.fitting(LAUNCH).next() else {
        return Ok(());
    };
    let id = &taken.id;
    Err(StartError::Parts(format!(
        "The operation {id} claims {LAUNCH}, where the app of a desktop is launched. Give it another path."
    )))
}

type Parts = Vec<(Role, Surface)>;

fn shared_addresses(config: &Config) -> Vec<(&Address, Parts)> {
    let listen = &config.listen;
    let mut shared: Vec<(&Address, Parts)> = Vec::new();
    for (role, surface, address) in [
        (Role::Web, Surface::Web, &listen.web),
        (Role::Api, Surface::Api, &listen.api),
        (Role::Mcp, Surface::Mcp, &listen.mcp),
    ] {
        if !config.roles.has(role) {
            continue;
        }
        match shared.iter_mut().find(|(other, _)| other.is(address)) {
            Some((_, parts)) => parts.push((role, surface)),
            None => shared.push((address, vec![(role, surface)])),
        }
    }
    shared
}

/// `for_one_person`: the rules of an installation for one person hold here too, because a page that makes its own name point
/// at this computer could read what the private address answers.
async fn private_listener(
    config: &Config,
    parts: &ServerParts,
    stopping: &CancellationToken,
    for_one_person: bool,
) -> Result<Option<Bound>, StartError> {
    let Some(address) = &config.listen.private else {
        return Ok(None);
    };
    let listener = bind(address).await?;
    let router = private::router(Private {
        checks: parts.readiness.clone(),
        metrics: parts.metrics.clone(),
        stopping: stopping.clone(),
    });
    #[cfg(feature = "test-controls")]
    let router = match parts.controls.clone() {
        Some(controls) => router.merge(controls.router()),
        None => router,
    };
    if !for_one_person {
        return Ok(Some(Bound { listener, router }));
    }
    let port = listener.local_addr().map_or(address.port, |at| at.port());
    let router = from_this_computer(router, port);
    Ok(Some(Bound { listener, router }))
}

async fn bind(address: &Address) -> Result<TcpListener, StartError> {
    let (port, setting) = (address.port, address.setting);
    let bound = TcpListener::bind((address.host.as_str(), port)).await;
    bound.map_err(|error| match error.kind() {
        ErrorKind::AddrInUse => StartError::PortTaken { port, setting },
        _ => StartError::Listen {
            address: format!("{}:{port}", address.host),
            setting,
            reason: error.to_string(),
        },
    })
}

fn address_of(bound: &Bound) -> Option<SocketAddr> {
    bound.listener.local_addr().ok()
}

#[cfg(test)]
mod tests {
    use ever_pinler_core::access::AccessRule;
    use ever_pinler_http::{ModuleRouter, OperationPolicy, routes};
    use ever_pinler_plugin_api::tool::ToolPolicy;

    use super::*;

    #[utoipa::path(post, path = "/v1/local/launch", operation_id = "takeLaunch")]
    async fn take_launch() {}

    #[utoipa::path(get, path = "/v1/local/{what}", operation_id = "readLocal")]
    async fn read_local() {}

    #[utoipa::path(get, path = "/v1/local/launches", operation_id = "listLaunches")]
    async fn list_launches() {}

    fn api(router: ModuleRouter<()>) -> Api {
        let (_, document, _) = router.into_parts();
        Api {
            router: Router::new(),
            document,
        }
    }

    fn policy() -> OperationPolicy {
        OperationPolicy::new(AccessRule::signed_in(), ToolPolicy::exempt("a test"))
    }

    #[test]
    fn an_operation_at_the_address_of_the_launch_stops_the_start() {
        for (router, id) in [
            (
                ModuleRouter::new().route(routes!(take_launch), policy()),
                "takeLaunch",
            ),
            (
                ModuleRouter::new().route(routes!(read_local), policy()),
                "readLocal",
            ),
        ] {
            let refused = launch_is_free(&api(router)).map_err(|error| error.to_string());
            let refused = refused.expect_err("the address is the server's");
            assert!(refused.contains(id), "{refused}");
            assert!(refused.contains(LAUNCH), "{refused}");
        }
        let beside = ModuleRouter::new().route(routes!(list_launches), policy());
        assert_eq!(launch_is_free(&api(beside)), Ok(()));
    }
}
