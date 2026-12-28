// SPDX-License-Identifier: Apache-2.0
//! A small app in a folder, a person for every cookie, and a client.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::request::{Builder, Parts};
use axum::http::{HeaderMap, Request, StatusCode};
use axum::response::Response;
use ever_pinler_auth::native::InOwnWorkspace;
use ever_pinler_auth::{CredentialProvider, NOT_A_MEMBER, no_credential};
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::id::{KeyId, PersonId, WorkspaceId};
use ever_pinler_core::name::{ModuleId, WorkspaceName};
use ever_pinler_core::principal::{Caller, Person, Principal, Role, Workspace, WorkspaceKind};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiResult, AppAddress, ModuleSwitches, Operations, no_operation};
use ever_pinler_web::{AppFiles, BootSources, FrontDoor, NoArrivals, SignIn};
use serde_json::Value;
use time::macros::datetime;
use tower::ServiceExt as _;
use uuid::Uuid;

pub(crate) const OWN: &str = "https://app.example.com";
pub(crate) const KEY: &str = "session=a-key-nobody-may-read";

/// The cookie of a key session the server cannot end now.
pub(crate) const NOT_NOW: &str = "pinler_session=not-now";

/// Knows a person or a key by the value of one cookie.
struct Cookies;

#[async_trait]
impl CredentialProvider for Cookies {
    async fn resolve(
        &self,
        parts: &Parts,
        _: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        assert!(!parts.headers.contains_key("authorization"));
        let Some(sent) = parts.headers.get("cookie") else {
            return Ok(None);
        };
        let person = Person {
            id: PersonId(Uuid::from_u128(3)),
            own_workspace: WorkspaceId(Uuid::from_u128(1)),
            role: Role::Editor,
        };
        let caller = match sent.to_str().expect("a text") {
            KEY => Caller::OperatorKey,
            "session=program" => Caller::IntegrationKey {
                id: KeyId(Uuid::from_u128(7)),
                scopes: std::iter::empty().collect(),
            },
            "session=demo" => Caller::DemoRole {
                id: "founder".to_owned(),
            },
            "session=owner" => Caller::LocalOwner,
            "session=visitor" => Caller::Visitor {
                person,
                expires_at: Some(datetime!(2030-01-02 03:04:05 UTC)),
            },
            "session=left" if parts.extensions.get::<InOwnWorkspace>().is_none() => {
                return Err(Problem::forbidden(NOT_A_MEMBER, "Not yours."));
            }
            "session=account" | "session=left" => Caller::Account(person),
            "session=broken" => return Err(Problem::unavailable("database", "Not now.")),
            _ => return Err(no_credential()),
        };
        let workspace = Workspace {
            id: WorkspaceId(Uuid::from_u128(1)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        Ok(Some(Principal { workspace, caller }))
    }

    async fn end_key_session(&self, parts: &Parts) -> Result<(), Problem> {
        let sent = parts.headers.get("cookie");
        let sent = sent.map(|sent| sent.to_str().expect("a text"));
        if sent.is_some_and(|sent| sent.contains(NOT_NOW)) {
            return Err(Problem::unavailable("database", "Not now."));
        }
        Ok(())
    }
}

/// The module `notes` is off for a workspace and on for the installation.
struct NoNotes;

#[async_trait]
impl ModuleSwitches for NoNotes {
    async fn is_on(&self, module: &ModuleId, scope: Option<&TenantScope>) -> ApiResult<bool> {
        Ok(scope.is_none() || module.as_str() != "notes")
    }
}

pub(crate) fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(folder.join("assets")).expect("a folder");
    folder
}

pub(crate) fn write(folder: &Path, name: &str, text: &str) {
    std::fs::write(folder.join(name), text).expect("a file");
}

/// The host with the app of this folder, no page of a module and no operation.
pub(crate) fn door(folder: &Path) -> FrontDoor {
    write(folder, "index.html", "<head></head><p>the app</p>");
    FrontDoor {
        files: Some(AppFiles::open(folder).expect("an app")),
        pages: Router::new(),
        api: Router::new().fallback(no_operation),
        operations: Operations::default(),
        address: AppAddress(Some(OWN.parse().expect("an address"))),
        boot: BootSources {
            credentials: Arc::new(Cookies),
            switches: Arc::new(NoNotes),
            arrivals: Arc::new(NoArrivals),
            modules: vec![
                ModuleId::from_static("notes"),
                ModuleId::from_static("words"),
            ],
            sign_in: SignIn::default(),
            demo: None,
            ever_apps: BTreeMap::new(),
        },
        local_owner: None,
        key_sessions: None,
    }
}

#[derive(Debug)]
pub(crate) struct Answer {
    pub(crate) status: StatusCode,
    pub(crate) headers: HeaderMap,
    pub(crate) text: String,
}

impl Answer {
    pub(crate) fn header(&self, name: &str) -> &str {
        let value = self.headers.get(name);
        value.map_or("", |value| value.to_str().expect("a text"))
    }

    pub(crate) fn json(&self) -> Value {
        serde_json::from_str(&self.text).expect("a document")
    }

    /// The status and the sentence of a refusal.
    pub(crate) fn refusal(&self) -> (u16, String) {
        let problem = self.json();
        let sentence = problem["message"].as_str().expect("a sentence");
        (self.status.as_u16(), sentence.to_owned())
    }
}

pub(crate) fn request(method: &str, path: &str) -> Builder {
    Request::builder().method(method).uri(path)
}

pub(crate) async fn ask(app: &Router, asked: Builder) -> Answer {
    let asked = asked.body(Body::empty()).expect("a request");
    answer_of(app.clone().oneshot(asked).await.expect("an answer")).await
}

/// An answer, read to its end.
pub(crate) async fn answer_of(answer: Response) -> Answer {
    let (parts, body) = answer.into_parts();
    let body = to_bytes(body, 65_536).await.expect("a body");
    Answer {
        status: parts.status,
        headers: parts.headers,
        text: String::from_utf8(body.to_vec()).expect("a text"),
    }
}

pub(crate) async fn get(app: &Router, path: &str) -> Answer {
    ask(app, request("GET", path)).await
}
