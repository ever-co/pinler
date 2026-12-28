// SPDX-License-Identifier: Apache-2.0
//! The tool server: every tool of the installation for agents, over the protocol of agent tools (JSON-RPC over HTTP,
//! without sessions, answers in JSON).
//!
//! The door checks the request in the order the old server did, then the credential through the same provider as the
//! API. A caller sees the tools the guard would let it call, in the modules its workspace switched on. A call goes to
//! the API router of the same process with the caller's own credential, so the guard, the rate limits and the records
//! are those of the API.
//!
//! | Address | Answer |
//! |---|---|
//! | `POST /mcp` (also `/mcp/`, `/MCP`) | the messages of the protocol |
//! | any other method there | 405, `Allow: POST` |
//! | `GET /health` | `{"status":"ok"}` |

mod agents;
mod answer;
mod call;
mod door;
mod printed;
mod protocol;
mod refusal;
mod registry;

use std::sync::Arc;

use axum::Router;
use axum::routing::any;
use ever_pinler_auth::{CredentialProvider, Guard};
use ever_pinler_http::ModuleSwitches;
use ever_pinler_module_api::AgentTool;

pub use protocol::{LATEST, MOST_MESSAGES, REVISIONS};

/// What the tool server works with.
#[derive(Clone)]
pub struct ToolServer {
    /// The routes of the API with their guard. A call goes here.
    pub api: Router,
    /// Every tool of the installation.
    pub tools: Vec<AgentTool>,
    /// Who calls: the provider of the API.
    pub provider: Arc<dyn CredentialProvider>,
    /// The guard of the API: whether a caller may call an operation, and the limits of each caller.
    pub guard: Guard,
    /// Whether a workspace switched a module on.
    pub switches: Arc<dyn ModuleSwitches>,
    /// The origins a browser may call from (`PINLER_MCP_ORIGINS`), compared letter by letter.
    pub origins: Vec<String>,
}

impl ToolServer {
    /// Its addresses.
    pub fn router(self) -> Router {
        let server = Arc::new(self);
        let messages = any(door::answer).with_state(server);
        Router::new()
            .route("/mcp", messages.clone())
            .route("/mcp/", messages.clone())
            .route("/MCP", messages)
            .route("/health", any(door::health))
    }
}
