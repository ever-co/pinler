// SPDX-License-Identifier: Apache-2.0
//! An agent tool as an agent server on another machine needs it: what the agent reads, and how a call becomes a request.

use ever_pinler_module_api::AgentTool;
use ever_pinler_plugin_api::tool::ToolHints;
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;

/// A tool this caller may use.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentTool)]
pub(crate) struct ToolView {
    name: String,
    /// The text an agent reads.
    description: String,
    /// The module it belongs to.
    module: String,
    hints: HintsView,
    /// The JSON schema of its input: one flat object.
    #[schema(value_type = Object)]
    input_schema: Value,
    /// The operation it calls. Null: it is code of the server.
    #[schema(required)]
    operation: Option<OperationView>,
    /// How the input becomes a request, as the API document has it in `x-pinler-tool`.
    #[schema(value_type = Object)]
    note: Value,
}

/// Marks of a tool. One that is absent was not declared.
#[derive(Debug, Clone, Copy, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = AgentToolHints)]
struct HintsView {
    /// It changes nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    read_only: Option<bool>,
    /// What it changes cannot be brought back.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    destructive: Option<bool>,
    /// A second call with the same input does nothing more.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    idempotent: Option<bool>,
    /// It reaches beyond Pinler.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    open_world: Option<bool>,
}

impl From<ToolHints> for HintsView {
    fn from(hints: ToolHints) -> Self {
        Self {
            read_only: hints.read_only,
            destructive: hints.destructive,
            idempotent: hints.idempotent,
            open_world: hints.open_world,
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[schema(as = AgentToolOperation)]
struct OperationView {
    id: String,
    method: String,
    path: String,
}

impl From<&AgentTool> for ToolView {
    fn from(tool: &AgentTool) -> Self {
        let operation = tool.operation.as_ref().map(|operation| OperationView {
            id: operation.id.clone(),
            method: operation.method.to_string(),
            path: operation.path.clone(),
        });
        Self {
            name: tool.note.name.to_string(),
            description: tool.description.clone(),
            module: tool.module.to_string(),
            hints: tool.hints.into(),
            input_schema: tool.input.clone(),
            operation,
            note: serde_json::to_value(&tool.note).unwrap_or_default(),
        }
    }
}
