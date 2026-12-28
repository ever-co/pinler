// SPDX-License-Identifier: Apache-2.0
//! A server as the program puts it together: from a registry, the settings of an operator and a database.
#![expect(
    clippy::expect_used,
    unreachable_pub,
    dead_code,
    reason = "a test stops where it fails, and the example module does more than this test asks for"
)]

mod common;
#[path = "../../module-api/tests/example_module/store.rs"]
mod store;
#[path = "../../module-api/tests/example_module/words.rs"]
mod words;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{HeaderValue, Request, StatusCode};
use axum::routing::get;
use ever_pinler_api::compose;
use ever_pinler_auth::CredentialProvider;
use ever_pinler_core::access::{AccessRule, CredentialNeed};
use ever_pinler_core::async_trait;
use ever_pinler_core::env::Env;
use ever_pinler_core::name::{ModuleId, PartId, TableName};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::{ModuleRouter, OperationPolicy, routes};
use ever_pinler_module_api::{ExportSink, Module, ModuleContext, PlanError, WorkspaceOrder};
use ever_pinler_plugin_api::Version;
use ever_pinler_plugin_api::manifest::Manifest;
use ever_pinler_plugin_api::outbound::{HttpRequest, Reason};
use ever_pinler_plugin_api::tool::ToolPolicy;
use ever_pinler_plugin_host::{Registry, migration_set};
use ever_pinler_server::{
    Config, Role, ServerParts, StartError, host_migrations, invite, product, start,
};
use ever_pinler_test_utils::{operator_of, two_workspaces};
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use crate::common::{OPERATOR_KEYS, config, place, private, send};
use crate::words::WordsModule;

/// The name of a workspace is the key of its operator.
struct Names;

#[async_trait]
impl CredentialProvider for Names {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = parts.headers.get("authorization");
        let workspaces = two_workspaces().into_iter();
        let mut found = workspaces.filter(|one| sent.is_some_and(|key| key == one.name.as_str()));
        Ok(found.next().map(|workspace| operator_of(&workspace)))
    }
}

/// A module that does nothing.
struct Quiet(&'static str);

impl Module for Quiet {
    fn id(&self) -> ModuleId {
        ModuleId::from_static(self.0)
    }

    fn manifest(&self) -> Manifest {
        let version = Version::new(1, 0, 0);
        Manifest::module(self.id(), "Quiet", "Does nothing.", version)
    }
}

#[utoipa::path(post, path = "/v1/local/launch", operation_id = "takeLaunch", responses((status = 204)))]
async fn take_launch() {}

/// A module that declares the address where a desktop launches its app.
struct Launcher;

impl Module for Launcher {
    fn id(&self) -> ModuleId {
        ModuleId::from_static("launcher")
    }

    fn manifest(&self) -> Manifest {
        let version = Version::new(1, 0, 0);
        Manifest::module(self.id(), "Launcher", "Claims the launch.", version)
    }

    fn router(&self) -> ModuleRouter<ModuleContext> {
        let policy = OperationPolicy::new(AccessRule::signed_in(), ToolPolicy::exempt("a test"));
        ModuleRouter::new().route(routes!(take_launch), policy)
    }
}

async fn database() -> TestDatabase {
    let words = WordsModule.migrations().expect("the tables of the module");
    TestDatabase::migrated([migration_set(), words]).await
}

/// A database that nobody reaches.
const NOWHERE: (&str, &str) = (
    "DATABASE_URL",
    "postgres://someone:made-up@127.0.0.1:9/nothing",
);

/// What `product` makes of the variables of an operator.
async fn made_of(
    variables: &[(&str, &str)],
    registry: &Registry,
) -> Result<ServerParts, StartError> {
    let pairs = variables.iter().chain([&OPERATOR_KEYS]);
    let pairs = pairs.map(|(name, value)| ((*name).to_owned(), (*value).to_owned()));
    let env: Env<HashMap<String, String>> = Env::from_source(pairs.collect());
    product(&config(variables), &env, registry).await
}

async fn parts(database: &TestDatabase, more: &[(&str, &str)]) -> ServerParts {
    let addresses = database.addresses();
    let mut variables = vec![
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
    ];
    variables.extend(more);
    let registry = Registry::default()
        .module(WordsModule)
        .module(Quiet("quiet"));
    let parts = made_of(&variables, &registry).await;
    ServerParts {
        credentials: Arc::new(Names),
        ..parts.expect("a sound build")
    }
}

/// How the list of words answers this workspace.
async fn words_for(server: &ever_pinler_server::Running, key: &str) -> (StatusCode, Value) {
    let api = server.address(Role::Api).expect("an address");
    let request = Request::get("/v1/words").header("authorization", key);
    let request = request.body(Body::empty()).expect("a request");
    let answer = send(api, request).await;
    let body = serde_json::from_str(&answer.text).expect("an answer in JSON");
    (answer.status, body)
}

#[tokio::test]
async fn a_workspace_switches_a_module_off_and_its_routes_say_so() {
    let database = database().await;
    let parts = parts(&database, &[]).await;
    let cx = parts.modules[0].context.clone();
    let server = start(&config(&[]), parts).await.expect("a server");
    assert_eq!(words_for(&server, "acme").await.0, StatusCode::OK);

    let [acme, _] = two_workspaces();
    let scope = TenantScope::for_workspace(acme.id);
    let txn = cx.db().tenant_txn(&scope).await.expect("a transaction");
    let words = PartId::parse("words").expect("an id");
    let switched = cx.parts().switch(&txn, &words, false).await;
    switched.expect("it can be switched off");
    txn.commit().await.expect("the end");

    let (status, problem) = words_for(&server, "acme").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(problem["code"], "module_off");
    assert_eq!(words_for(&server, "birch").await.0, StatusCode::OK);
    assert!(server.stop().await);
}

/// Adds a word to the first workspace and gives its length as soon as it is measured.
async fn add_and_look(server: &ever_pinler_server::Running, looks: usize) -> Option<u64> {
    let api = server.address(Role::Api).expect("an address");
    let request = Request::post("/v1/words").header("authorization", "acme");
    let request = request.header("content-type", "application/json");
    let request = request.body(Body::from(r#"{"text":"pinboard"}"#));
    let answer = send(api, request.expect("a request")).await;
    assert_eq!(answer.status, StatusCode::CREATED, "{}", answer.text);
    for _ in 0..looks {
        let (_, words) = words_for(server, "acme").await;
        if let Some(length) = words[0]["length"].as_u64() {
            return Some(length);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    None
}

#[tokio::test]
async fn a_server_does_in_the_background_what_a_request_left_to_do() {
    let database = database().await;
    let answers_only = config(&[("PINLER_ROLES", "api")]);
    let server = start(&answers_only, parts(&database, &[]).await).await;
    let server = server.expect("a server");
    assert_eq!(add_and_look(&server, 10).await, None);
    assert!(server.stop().await);

    // The request wrote an event, its consumer queued a job, and the job measures the word.
    let server = start(&config(&[]), parts(&database, &[]).await).await;
    let server = server.expect("a server");
    assert_eq!(add_and_look(&server, 300).await, Some(8));
    assert!(server.stop().await);
}

#[tokio::test]
async fn every_setting_of_a_part_is_read_before_the_database_is_touched() {
    for (name, value) in [
        ("PINLER_JOBS_PARALLEL", "0"),
        ("PINLER_CREDENTIALS_SECRET", "too-short"),
        ("PINLER_EXTRA_CA_CERTS", "no-such-file.pem"),
        ("PINLER_TEST_HOSTS", "shop.pinler.com=127.0.0.1"),
    ] {
        let registry = Registry::default().module(WordsModule);
        let refused = made_of(&[NOWHERE, (name, value)], &registry).await;
        let refused = refused.expect_err("a refusal").to_string();
        assert!(refused.contains(name), "{refused}");
        assert!(!refused.contains("too-short"), "{refused}");
    }
}

#[tokio::test]
async fn a_module_calls_other_servers_through_the_guard() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    let port = listener.local_addr().expect("an address").port();
    let site = Router::new().route("/", get(async || "open"));
    tokio::spawn(axum::serve(listener, site).into_future());

    let database = database().await;
    let invented = format!("shop.test=127.0.0.1:{port}");
    let parts = parts(&database, &[("PINLER_TEST_HOSTS", invented.as_str())]).await;
    let outbound = parts.modules[0].context.outbound();
    let call = async |address: &str| {
        let address = address.parse().expect("an address");
        outbound.send(HttpRequest::get(address)).await
    };
    let answer = call("http://shop.test/").await.expect("an answer");
    assert_eq!(answer.body.0, b"open");
    let refused = call(&format!("http://127.0.0.1:{port}/")).await;
    let refused = refused.expect_err("this computer is no site");
    assert_eq!(refused.reason, Reason::AddressNotPublic);
}

#[tokio::test]
async fn a_module_the_operator_left_out_has_no_route() {
    let database = database().await;
    let parts = parts(&database, &[("PINLER_MODULES", "quiet")]).await;
    let server = start(&config(&[]), parts).await.expect("a server");
    let (status, problem) = words_for(&server, "acme").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{problem}");
    server.stop().await;
}

#[tokio::test]
async fn a_server_carries_out_what_a_module_ordered_about_a_workspace() {
    let database = database().await;
    let parts = parts(&database, &[]).await;
    let cx = parts.modules[0].context.clone();
    let server = start(&config(&[]), parts).await.expect("a server");
    assert_eq!(add_and_look(&server, 300).await, Some(8));

    let [acme, birch] = two_workspaces();
    let txn = cx.db().plain_txn().await.expect("a transaction");
    let order = WorkspaceOrder::Erase(acme.id);
    let ordered = cx.workspaces().order(&txn, order).await;
    ordered.expect("an order");
    txn.commit().await.expect("an order");
    let mut is_there = true;
    for _ in 0..300 {
        let found = cx.workspaces().get(acme.id).await;
        is_there = found.expect("the list").is_some();
        if !is_there {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(!is_there, "the order is still open after a minute");
    let other = cx.workspaces().get(birch.id).await;
    assert!(other.expect("the list").is_some());
    server.stop().await;
}

/// The boot document asks the same question for a person with an account.
#[tokio::test]
async fn a_server_knows_that_work_is_on_its_way_into_a_workspace_until_it_is_there() {
    let database = database().await;
    let parts = parts(&database, &[]).await;
    let arrivals = parts.arrivals.clone();
    let cx = parts.modules[0].context.clone();
    let [acme, birch] = two_workspaces();
    let awaits = async |workspace| arrivals.awaits(workspace).await.expect("an answer");
    assert!(!awaits(birch.id).await);

    let txn = cx.db().plain_txn().await.expect("a transaction");
    let (from, to) = (acme.id, birch.id);
    let ordered = cx
        .workspaces()
        .order(&txn, WorkspaceOrder::Move { from, to });
    ordered.await.expect("an order");
    txn.commit().await.expect("an order");
    assert!(awaits(to).await);
    assert!(!awaits(from).await);

    let server = start(&config(&[]), parts).await.expect("a server");
    let mut is_on_its_way = true;
    for _ in 0..300 {
        is_on_its_way = awaits(to).await;
        if !is_on_its_way {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(!is_on_its_way, "the order is still open after a minute");
    let source = cx.workspaces().get(from).await;
    assert!(source.expect("the list").is_none());
    server.stop().await;
}

/// The same database after an update to a build that lost the module of words.
#[tokio::test]
async fn a_server_names_a_module_that_kept_data_and_is_not_in_its_build() {
    let database = database().await;
    let before = parts(&database, &[]).await;
    let strangers = before.life.expect("a database").strangers().await;
    assert_eq!(strangers, Ok(Vec::new()));

    let addresses = database.addresses();
    let variables = [
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
    ];
    let after = made_of(&variables, &Registry::default().module(Quiet("quiet"))).await;
    let after = after.expect("it starts all the same");
    let strangers = after.life.expect("a database").strangers().await;
    assert_eq!(strangers, Ok(vec!["words".to_owned()]));
}

#[tokio::test]
async fn a_server_without_an_api_keeps_its_modules() {
    let database = database().await;
    let parts = parts(&database, &[]).await;
    let cx = parts.modules[0].context.clone();
    let mut config = config(&[("PINLER_ROLES", "worker")]);
    config.listen.private = Some(private());
    let server = start(&config, parts).await.expect("a server");
    let [acme, _] = two_workspaces();
    let scope = TenantScope::for_workspace(acme.id);
    let settings = cx.settings::<Value>(&scope).await;
    assert!(settings.is_ok(), "{settings:?}");

    let ready = server.private_address().expect("a private address");
    let ready = common::get(ready, "/ready").await;
    assert_eq!(ready.status, StatusCode::OK, "{}", ready.text);
    assert!(ready.text.contains("database"), "{}", ready.text);
    server.stop().await;
    let settings = cx.settings::<Value>(&scope).await;
    assert!(settings.is_err(), "the host ends with its server");
}

#[tokio::test]
async fn a_module_that_claims_the_launch_address_stops_the_start() {
    let database = database().await;
    let addresses = database.addresses();
    let variables = [
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
    ];
    let registry = Registry::default().module(WordsModule).module(Launcher);
    let parts = made_of(&variables, &registry).await.expect("a sound build");
    let refused = start(&config(&[]), parts).await.err();
    let refused = refused.expect("a refusal");
    let names_it = |said: &str| said.contains("takeLaunch") && said.contains("/v1/local/launch");
    assert!(
        matches!(&refused, StartError::Parts(said) if names_it(said)),
        "{refused}"
    );
}

#[tokio::test]
async fn a_wrong_choice_of_the_operator_stops_the_start() {
    let registry = Registry::default().module(WordsModule);
    let refused = async |variables: &[(&str, &str)]| {
        let refused = made_of(variables, &registry).await;
        refused.expect_err("a refusal")
    };
    let unknown = refused(&[("PINLER_MODULES", "words, letters"), NOWHERE]).await;
    assert_eq!(
        unknown.to_string(),
        "PINLER_MODULES names letters, which is not in this build"
    );
    let unreachable = refused(&[NOWHERE]).await;
    assert!(
        matches!(unreachable, StartError::Database(_)),
        "{unreachable}"
    );
    assert!(
        !unreachable.to_string().contains("made-up"),
        "{unreachable}"
    );
}

/// The kept answers to requests, as far as this test has to know them.
mod request_key {
    use sea_orm::entity::prelude::*;
    use time::OffsetDateTime;

    #[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel)]
    #[sea_orm(table_name = "host_request_keys")]
    pub struct Model {
        #[sea_orm(primary_key, auto_increment = false)]
        pub workspace_id: Uuid,
        #[sea_orm(primary_key, auto_increment = false)]
        pub operation: String,
        #[sea_orm(primary_key, auto_increment = false)]
        pub key: String,
        pub digest: Vec<u8>,
        pub created_at: OffsetDateTime,
    }

    #[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
    pub enum Relation {}

    impl ActiveModelBehavior for ActiveModel {}
}

/// A row policy hides these rows from a role that names no workspace, so the wrong role would remove none and say nothing.
#[tokio::test]
async fn a_server_forgets_the_request_keys_of_every_workspace_after_thirty_days() {
    let database = database().await;
    let parts = parts(&database, &[]).await;
    let now = parts.clock.now();
    let owner = database.owner().await;
    let txn = owner.txn().await.expect("a transaction");
    for workspace in two_workspaces() {
        for (key, days) in [("old", 31), ("young", 29)] {
            let row = request_key::Model {
                workspace_id: workspace.id.uuid(),
                operation: "addWord".to_owned(),
                key: key.to_owned(),
                digest: vec![0; 32],
                created_at: now - time::Duration::days(days),
            };
            let row = row.into_active_model().reset_all();
            let added = request_key::Entity::insert(row).exec(txn.conn()).await;
            added.expect("a key");
        }
    }
    txn.commit().await.expect("four keys");

    let server = start(&config(&[]), parts).await.expect("a server");
    let mut left = Vec::new();
    for _ in 0..300 {
        let txn = owner.txn().await.expect("a transaction");
        let rows = request_key::Entity::find().all(txn.conn()).await;
        left = rows
            .expect("the keys")
            .into_iter()
            .map(|row| row.key)
            .collect();
        if left.len() < 4 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert_eq!(left, ["young", "young"]);
    assert!(server.stop().await);
}

/// The tests of a module see its own tables alone. Here they stand beside those of the host and of every other module.
#[tokio::test]
async fn the_tables_of_this_build_keep_every_rule_together() {
    let build = compose();
    let of_modules = build.modules().iter();
    let of_modules = of_modules.filter_map(|module| module.migrations());
    let tables = host_migrations().into_iter().chain(of_modules);
    let database = TestDatabase::migrated(tables).await;
    let status = database.migrator().status(&database.app().await).await;
    let status = status.expect("a status");
    assert!(
        status.iter().all(|set| set.pending.is_empty()),
        "{status:?}"
    );
}

/// Takes the rows of an export and keeps none.
struct Unread;

#[async_trait]
impl ExportSink for Unread {
    async fn row(&mut self, _: &TableName, _: Value) -> Result<(), PlanError> {
        Ok(())
    }
}

/// An export asks every table of every plan for its rows in the order the plan names. A plan that orders a table by a
/// column it lacks stops the export of every workspace, so it stops this one, which has no rows, too.
#[tokio::test]
async fn every_plan_of_this_build_reads_its_tables() {
    let database = TestDatabase::migrated(host_migrations()).await;
    let addresses = database.addresses();
    let variables = [
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
    ];
    let parts = made_of(&variables, &compose()).await.expect("this build");
    let life = parts.life.expect("a database");
    let [acme, _] = two_workspaces();
    let exported = life.export(acme.id, &mut Unread).await;
    let exported = exported.expect("every table is read");
    let exported = exported.expect("the workspace is there");
    assert_eq!(exported.missing, Vec::<String>::new());
}

#[tokio::test]
async fn only_a_build_without_parts_starts_without_a_database() {
    let with_a_module = made_of(&[], &Registry::default().module(Quiet("quiet"))).await;
    let refused = with_a_module.expect_err("a refusal").to_string();
    assert_eq!(refused, "DATABASE_URL is required but not set");

    let bare = made_of(&[], &Registry::default()).await.expect("no parts");
    let server = start(&config(&[]), bare).await.expect("a server");
    assert!(server.stop().await);
}

/// Opens the app of a desktop and gives the cookie of its owner.
async fn signed_in(server: &ever_pinler_server::Running, config: &Config) -> HeaderValue {
    let web = server.address(Role::Web).expect("an address");
    let folder = config.data_folder.as_ref().expect("a folder");
    let invitation = invite(folder).await.expect("an invitation");
    let launch = invitation.address.reveal();
    let launch = launch.strip_prefix(&invitation.base_url);
    let opened = common::get(web, launch.expect("an address of the app")).await;
    opened.headers["set-cookie"].clone()
}

/// What the app of a desktop gets at this path.
async fn in_app(
    server: &ever_pinler_server::Running,
    cookie: &HeaderValue,
    path: &str,
) -> (StatusCode, Value) {
    let web = server.address(Role::Web).expect("an address");
    let request = Request::get(path).header("cookie", cookie);
    let answer = send(web, request.body(Body::empty()).expect("a request")).await;
    let body = serde_json::from_str(&answer.text).expect("an answer in JSON");
    (answer.status, body)
}

#[tokio::test]
async fn the_owner_of_a_desktop_works_in_the_one_workspace_of_the_installation() {
    let database = database().await;
    let folder = place("one-workspace");
    let folder = folder.to_str().expect("a path");
    let settings = [("PINLER_PROFILE", "desktop"), ("PINLER_DATA_DIR", folder)];
    let first = parts(&database, &settings).await.local_workspace;
    let first = first.expect("a workspace");
    assert_eq!(first.name.as_str(), "local");

    let parts = parts(&database, &settings).await;
    assert_eq!(parts.local_workspace.as_ref(), Some(&first), "it is kept");
    let config = config(&settings);
    let server = start(&config, parts).await.expect("a server");
    let cookie = signed_in(&server, &config).await;
    let found = in_app(&server, &cookie, "/api/v1/words").await;
    assert_eq!(found, (StatusCode::OK, json!([])));
    server.stop().await;
}

#[tokio::test]
async fn the_app_knows_a_module_that_is_off_from_one_that_was_left_out() {
    let database = database().await;
    let folder = place("switched");
    let folder = folder.to_str().expect("a path");
    let addresses = database.addresses();
    let settings = [
        ("PINLER_PROFILE", "desktop"),
        ("PINLER_DATA_DIR", folder),
        ("PINLER_MODULES", "words, quiet"),
        ("DATABASE_URL", addresses.owner.as_str()),
        ("PINLER_RUNTIME_DATABASE_URL", addresses.runtime.as_str()),
    ];
    let registry = Registry::default().module(WordsModule);
    let registry = registry.module(Quiet("quiet")).module(Quiet("silent"));
    let parts = made_of(&settings, &registry).await.expect("a sound build");
    let cx = parts.modules[0].context.clone();
    let workspace = parts.local_workspace.clone().expect("a workspace");
    let config = config(&settings);
    let server = start(&config, parts).await.expect("a server");
    let cookie = signed_in(&server, &config).await;
    let (_, boot) = in_app(&server, &cookie, "/api/boot").await;
    let mut on: Vec<&str> = boot["modules"]
        .as_array()
        .expect("a list")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    on.sort_unstable();
    assert_eq!(
        (on, &boot["modulesOff"]),
        (vec!["quiet", "words"], &json!([]))
    );

    let scope = TenantScope::for_workspace(workspace.id);
    let txn = cx.db().tenant_txn(&scope).await.expect("a transaction");
    let quiet = PartId::parse("quiet").expect("an id");
    let switched = cx.parts().switch(&txn, &quiet, false).await;
    switched.expect("it can be switched off");
    txn.commit().await.expect("the end");
    let (_, boot) = in_app(&server, &cookie, "/api/boot").await;
    assert_eq!(boot["modules"], json!(["words"]));
    assert_eq!(boot["modulesOff"], json!(["quiet"]));
    server.stop().await;
}

#[tokio::test]
async fn only_a_desktop_has_a_workspace_of_its_own() {
    let bare = async |profile: &str| {
        let folder = place(&format!("bare-{profile}"));
        let folder = folder.to_str().expect("a path");
        let settings = [("PINLER_PROFILE", profile), ("PINLER_DATA_DIR", folder)];
        let parts = made_of(&settings, &Registry::default()).await;
        parts.expect("no parts").local_workspace
    };
    assert!(bare("desktop").await.is_some());
    assert!(bare("selfhost").await.is_none());
}
