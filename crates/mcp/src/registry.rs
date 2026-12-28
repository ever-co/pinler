// SPDX-License-Identifier: Apache-2.0
//! What a caller sees: the tools the guard would let it call, in the modules its workspace switched on.

use std::collections::BTreeMap;

use ever_pinler_core::name::ModuleId;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::ApiResult;
use ever_pinler_module_api::AgentTool;
use ever_pinler_plugin_api::tool::ToolHints;
use serde_json::{Map, Value, json};

use crate::ToolServer;

/// The dialect every input schema names.
const DIALECT: &str = "http://json-schema.org/draft-07/schema#";

impl ToolServer {
    /// The tools of this caller, in the order of the installation.
    pub(crate) async fn visible(&self, caller: &Principal) -> ApiResult<Vec<&AgentTool>> {
        let scope = TenantScope::of(caller);
        let mut switched: BTreeMap<&ModuleId, bool> = BTreeMap::new();
        let mut seen = Vec::new();
        for tool in self.tools.iter().filter(|tool| self.may_use(tool, caller)) {
            let on = match switched.get(&tool.module) {
                Some(on) => *on,
                None => self.switches.is_on(&tool.module, Some(&scope)).await?,
            };
            switched.insert(&tool.module, on);
            if on {
                seen.push(tool);
            }
        }
        Ok(seen)
    }

    /// The question the guard asks before the operation of the tool runs. The demo sees every tool, and the operation
    /// answers for those it keeps shut.
    pub(crate) fn may_use(&self, tool: &AgentTool, caller: &Principal) -> bool {
        let permits = self.guard.permits();
        let allowed = permits.may_see(&tool.access, tool.changes(), Some(caller));
        allowed.is_ok()
    }
}

/// A tool as `tools/list` shows it.
pub(crate) fn shown(tool: &AgentTool) -> Value {
    let mut schema = Map::new();
    schema.insert("$schema".to_owned(), DIALECT.into());
    if let Some(input) = tool.input.as_object() {
        schema.extend(input.clone());
    }
    json!({
        "name": tool.note.name,
        "description": tool.description,
        "inputSchema": schema,
        "annotations": marks(tool.hints),
        "execution": { "taskSupport": "forbidden" },
    })
}

/// The marks that are set. An absent one stays absent.
fn marks(hints: ToolHints) -> Map<String, Value> {
    let marks = [
        ("readOnlyHint", hints.read_only),
        ("destructiveHint", hints.destructive),
        ("idempotentHint", hints.idempotent),
        ("openWorldHint", hints.open_world),
    ];
    let set = marks
        .into_iter()
        .filter_map(|(name, mark)| Some((name.to_owned(), mark?.into())));
    set.collect()
}
