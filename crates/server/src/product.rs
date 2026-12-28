// SPDX-License-Identifier: Apache-2.0
//! Puts a server together: the parts of the build, what the operator set, and the database.

use std::sync::Arc;

use ever_pinler_core::clock::Clock;
use ever_pinler_core::env::{ConfigError, DeclaredEnv, Env, EnvVar, Source};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{Workspace, WorkspaceKind};
use ever_pinler_core::{PLATFORM_VERSION, async_trait};
use ever_pinler_db::{Connections, DatabaseSettings, Db, MigrationSet, Migrator};
use ever_pinler_events::{AuditLog, AuditTable};
use ever_pinler_fetch::{Client, FetchSettings, SystemResolver};
use ever_pinler_http::{ApiResult, request_key_migrations};
use ever_pinler_jobs::{JobTable, WorkerSettings};
use ever_pinler_life_cycle::{LifeCycle, LifeParts, host_plans};
use ever_pinler_module_api::Workspaces;
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_host::{
    Host, HostParts, Installation, PartTable, Registry, WorkspaceList, migration_set,
};
use ever_pinler_vault::{MasterKeyVault, Vault};
use ever_pinler_web::Arrivals;

use crate::background;
use crate::config::{Config, Profile};
use crate::demo::DemoFilled;
use crate::parts::{ServedModule, ServerParts};
use crate::private::Readiness;
use crate::running::StartError;
use crate::sign_in::{Accounts, SignInChoices};
#[cfg(feature = "test-controls")]
use crate::under_test;

/// The workspace of an installation for one person. The old setup gave it this name.
const LOCAL: WorkspaceName = WorkspaceName::from_static("local");

/// What a server is made of, for the parts of a registry. It brings the tables up to date. Only a build without modules
/// and plugins can do without a database.
///
/// A wrong choice of the operator stops it, with all reasons at once and before the database is touched.
pub async fn product<S: Source>(
    config: &Config,
    env: &Env<S>,
    registry: &Registry,
) -> Result<ServerParts, StartError> {
    let platform = Version::parse(PLATFORM_VERSION).map_err(refused)?;
    let installation = Installation::of(registry, env, &platform).map_err(refused)?;
    let parts = ServerParts::default();
    let is_for_one_person = config.profile == Profile::Desktop;
    let Some(settings) = &config.database else {
        if installation.manifests().next().is_none() {
            let local_workspace = is_for_one_person.then(|| unsaved_workspace(&parts));
            return Ok(ServerParts {
                local_workspace,
                ..parts
            });
        }
        return Err(refused("DATABASE_URL is required but not set"));
    };
    let sign_in = SignInChoices::read(env, config.profile)?;
    let vault = read(env, &MasterKeyVault::variables(), MasterKeyVault::read)?;
    let of_worker = read(env, &WorkerSettings::variables(), WorkerSettings::read)?;
    let of_worker = of_worker.stopping_within(config.stop_within);
    let is_production = config.profile == Profile::Hosted;
    let of_client = read(env, &FetchSettings::variables(), |env| {
        FetchSettings::read(env, is_production)
    })?;
    let trusted = of_client.certificates.iter();
    let trusted: Vec<Vec<u8>> = trusted.map(|one| one.to_vec()).collect();
    let installation = installation.trusting(trusted);
    let client = Client::new(of_client, Arc::new(SystemResolver::new())).map_err(refused)?;
    let client = Arc::new(client);

    #[cfg(feature = "test-controls")]
    let parts = under_test::with_its_own_time(parts, config, env)?;
    let migrator = Migrator::new(migrations(&installation));
    migrate(&migrator, settings, parts.clock.as_ref()).await?;

    let connections = Connections::open(settings).await.map_err(no_database)?;
    let db = connections.app.clone();
    let (clock, ids) = (parts.clock.clone(), parts.ids.clone());
    let queue = JobTable::new(db.clone(), clock.clone(), ids.clone());
    let events = background::events(&installation, &queue)?;
    let audit: Arc<dyn AuditLog> = Arc::new(AuditTable::new(clock.clone(), ids.clone()));
    let vault: Arc<dyn Vault> = Arc::new(vault);
    let workspaces = WorkspaceList::new(db.clone(), clock.clone(), ids.clone());
    let workspaces = Arc::new(for_whom(workspaces, is_for_one_person));
    let host = HostParts {
        db: db.clone(),
        clock: clock.clone(),
        ids: ids.clone(),
        public_url: config.public.web.clone(),
        jobs: Arc::new(queue.clone()),
        outbox: Arc::new(events),
        audit: audit.clone(),
        vault: vault.clone(),
        outbound: client.clone(),
        wires: client,
        metrics: parts.metrics.clone(),
        workspaces: workspaces.clone(),
        records: Arc::new(PartTable::new(db.clone())),
    };
    let host = started(installation, &host).await?;
    let life = life_of(LifeParts {
        owner: connections.owner.clone(),
        host: host.clone(),
        sets: migrator.sets().to_vec(),
        plans: host_plans(vault),
        audit,
        clock: parts.clock.clone(),
    });
    let life = life.await?;
    let work = background::Work {
        host: &host,
        connections: &connections,
        clock: &parts.clock,
        life: &life,
        is_demo: sign_in.as_ref().is_some_and(SignInChoices::is_demo),
    };
    let jobs = background::jobs(&work, queue, of_worker)?;
    let local_workspace = local_of(is_for_one_person, workspaces.as_ref()).await?;
    let of_demo = sign_in.as_ref().map(SignInChoices::demo_workspaces);
    let of_accounts = Accounts {
        host: &host,
        workspaces: workspaces.as_ref(),
        parts: &parts,
    };
    let (credentials, sign_in, key_sessions) = of_accounts.open(sign_in).await?;
    #[cfg(feature = "test-controls")]
    let parts = under_test::with_its_work(parts, &jobs);
    Ok(ServerParts {
        modules: served(&host),
        credentials,
        sign_in,
        key_sessions,
        local_workspace,
        switches: host.clone(),
        arrivals: Arc::new(OpenMoves(workspaces)),
        background: vec![Arc::new(jobs)],
        readiness: readiness(&db, of_demo.unwrap_or_default()),
        host: Some(host),
        life: Some(life),
        ..parts
    })
}

/// The orders of the host, as the app is told about them.
struct OpenMoves(Arc<WorkspaceList>);

#[async_trait]
impl Arrivals for OpenMoves {
    async fn awaits(&self, workspace: WorkspaceId) -> ApiResult<bool> {
        Ok(self.0.awaits_a_move(workspace).await?)
    }
}

/// The host with every part running. The log says what runs, and what the operator should change.
async fn started(installation: Installation, parts: &HostParts) -> Result<Arc<Host>, StartError> {
    let host = Host::start(installation, parts).map_err(refused)?;
    host.check_start().await.map_err(refused)?;
    for line in host.report().to_string().lines() {
        tracing::info!("{line}");
    }
    for advice in host.advice() {
        tracing::warn!("{advice}");
    }
    Ok(Arc::new(host))
}

/// The list of workspaces. The app of one person always keeps theirs.
fn for_whom(workspaces: WorkspaceList, is_for_one_person: bool) -> WorkspaceList {
    if is_for_one_person {
        return workspaces.keeping(LOCAL);
    }
    workspaces
}

/// Brings the tables up to date, and says which migrations it applied.
async fn migrate(
    migrator: &Migrator,
    settings: &DatabaseSettings,
    clock: &dyn Clock,
) -> Result<(), StartError> {
    let applied = migrator.up(settings, clock).await;
    for migration in applied.map_err(no_database)? {
        let (owner, name) = (migration.owner, migration.migration);
        tracing::info!(%owner, %name, "migrated");
    }
    Ok(())
}

/// The tables of the host itself, which every installation has whatever its modules are.
#[must_use]
pub fn host_migrations() -> Vec<MigrationSet> {
    vec![
        migration_set(),
        ever_pinler_jobs::migration_set(),
        ever_pinler_events::migration_set(),
        request_key_migrations(),
    ]
}

/// The tables of every module that runs, and those a module the operator left out has from before.
fn migrations(installation: &Installation) -> Vec<MigrationSet> {
    let running = installation.modules().iter();
    let running = running.filter_map(|module| module.module.migrations());
    let resting = installation.resting().iter();
    let resting = resting.filter_map(|module| module.module.migrations());
    let resting = resting.map(MigrationSet::left_out);
    let of_host = host_migrations().into_iter();
    of_host.chain(running).chain(resting).collect()
}

/// What exports, erases and moves workspaces. It names every module that kept data here and is gone from this build.
async fn life_of(parts: LifeParts) -> Result<Arc<LifeCycle>, StartError> {
    let life = LifeCycle::new(parts);
    let life = life.map_err(|problems| StartError::Parts(problems.join("\n")))?;
    for stranger in life.strangers().await.map_err(no_database)? {
        tracing::warn!(
            tables = %stranger,
            "a module that is not in this build has tables here, so no workspace can be erased or moved"
        );
    }
    Ok(Arc::new(life))
}

/// A build without modules keeps nothing, so its one workspace lasts as long as the server.
/// The workspace of the single person of a desktop, made once.
async fn local_of(
    is_for_one_person: bool,
    workspaces: &dyn Workspaces,
) -> Result<Option<Workspace>, StartError> {
    if !is_for_one_person {
        return Ok(None);
    }
    let found = workspaces.ensure(&LOCAL, WorkspaceKind::Operator).await;
    found.map(Some).map_err(no_database)
}

fn unsaved_workspace(parts: &ServerParts) -> Workspace {
    Workspace {
        id: WorkspaceId::new(parts.ids.as_ref()),
        name: LOCAL,
        kind: WorkspaceKind::Operator,
    }
}

fn served(host: &Host) -> Vec<ServedModule> {
    let modules = host.installation().modules().iter();
    let served = modules.filter_map(|module| {
        Some(ServedModule {
            module: module.module.clone(),
            context: host.context(&module.id)?.clone(),
        })
    });
    served.collect()
}

/// Reads the settings of a part from the variables it declares.
pub(crate) fn read<S: Source, T>(
    env: &Env<S>,
    variables: &[EnvVar],
    read: impl FnOnce(&DeclaredEnv) -> Result<T, ConfigError>,
) -> Result<T, StartError> {
    let declared = env.declared(variables);
    let declared = declared.map_err(|problems| {
        let problems = problems.iter().map(ToString::to_string);
        StartError::Parts(problems.collect::<Vec<_>>().join("\n"))
    })?;
    read(&declared).map_err(refused)
}

pub(crate) fn refused(error: impl std::fmt::Display) -> StartError {
    StartError::Parts(error.to_string())
}

pub(crate) fn no_database(error: impl std::fmt::Display) -> StartError {
    StartError::Database(error.to_string())
}

/// What the server waits for before it gets requests: its database, and on a demo the first fill of each workspace.
fn readiness(db: &Db, demo: Vec<WorkspaceName>) -> Vec<Arc<dyn Readiness>> {
    let database: Arc<dyn Readiness> = Arc::new(Database(db.clone()));
    if demo.is_empty() {
        return vec![database];
    }
    vec![database, Arc::new(DemoFilled::new(db.clone(), demo))]
}

/// The server is ready when its database answers.
struct Database(Db);

#[async_trait]
impl Readiness for Database {
    fn name(&self) -> &'static str {
        "database"
    }

    async fn check(&self) -> Result<(), String> {
        let answer = self.0.ping().await;
        answer.map_err(|_| "it does not answer".to_owned())
    }
}
