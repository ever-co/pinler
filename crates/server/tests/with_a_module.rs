// SPDX-License-Identifier: Apache-2.0
//! A module in a whole server: what it declares is what a client over the network gets.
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

use std::sync::Arc;

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{Request, StatusCode};
use ever_pinler_auth::{CredentialProvider, no_credential};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::{Caller, Principal, Workspace};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_db::Db;
use ever_pinler_db::testing::TestDatabase;
use ever_pinler_http::{ApiResult, ModuleSwitches};
use ever_pinler_module_api::Module as _;
use ever_pinler_module_api::testing::TestHost;
use ever_pinler_server::{Role, ServedModule, ServerParts, start};
use ever_pinler_test_utils::two_workspaces;
use serde_json::Value;

use crate::common::{Answer, config, get, send};
use crate::words::WordsModule;

/// Two keys of the operator, one per workspace.
struct Keys([Workspace; 2]);

#[async_trait]
impl CredentialProvider for Keys {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let Some(sent) = parts.headers.get("authorization") else {
            return Ok(None);
        };
        let names = self.0.iter().cloned();
        let mut keys = names.map(|workspace| (format!("Bearer {}", workspace.name), workspace));
        let found = keys.find(|(key, _)| sent == key.as_str());
        let (_, workspace) = found.ok_or_else(no_credential)?;
        let caller = Caller::OperatorKey;
        Ok(Some(Principal { workspace, caller }))
    }
}

/// The module is off for one workspace.
struct OffFor(WorkspaceId);

#[async_trait]
impl ModuleSwitches for OffFor {
    async fn is_on(&self, _: &ModuleId, scope: Option<&TenantScope>) -> ApiResult<bool> {
        Ok(scope.is_none_or(|scope| scope.workspace() != self.0))
    }
}

fn parts(db: Db) -> ServerParts {
    let workspaces = two_workspaces();
    let off = OffFor(workspaces[1].id);
    let words = ServedModule {
        context: TestHost::new(db).context(&WordsModule),
        module: Arc::new(WordsModule),
    };
    ServerParts {
        modules: vec![words],
        credentials: Arc::new(Keys(workspaces)),
        switches: Arc::new(off),
        ..ServerParts::default()
    }
}

fn refusal(answer: &Answer) -> (StatusCode, String) {
    let problem: Value = serde_json::from_str(&answer.text).expect("a problem");
    let code = problem["code"].as_str().expect("a code");
    (answer.status, code.to_owned())
}

#[tokio::test]
async fn a_module_answers_behind_the_guard() {
    let database = TestDatabase::migrated(WordsModule.migrations()).await;
    let server = start(&config(&[]), parts(database.app().await)).await;
    let server = server.expect("a server");
    let api = server.address(Role::Api).expect("an address");

    let nobody = refusal(&get(api, "/v1/words").await);
    assert_eq!(
        nobody,
        (StatusCode::UNAUTHORIZED, "credential_required".to_owned())
    );

    let add = Request::post("/v1/words")
        .header("authorization", "Bearer acme")
        .header("content-type", "application/json")
        .body(Body::from("{\"text\":\"tulip\"}"));
    let added = send(api, add.expect("a request")).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    let list = |key: &str| Request::get("/v1/words").header("authorization", key);
    let acme = list("Bearer acme").body(Body::empty()).expect("a request");
    let listed = send(api, acme).await;
    assert_eq!(listed.status, StatusCode::OK);
    assert!(listed.text.contains("tulip"), "{}", listed.text);

    let birch = list("Bearer birch").body(Body::empty()).expect("a request");
    let off = refusal(&send(api, birch).await);
    assert_eq!(off, (StatusCode::FORBIDDEN, "module_off".to_owned()));

    server.stop().await;
}
