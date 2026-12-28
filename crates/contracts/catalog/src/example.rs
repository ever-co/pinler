// SPDX-License-Identifier: Apache-2.0

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One made-up use of a tool: what goes in, the call it makes, what the service sends back, what a person gets.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Example {
    /// What the caller gives.
    pub input: Map<String, Value>,
    /// The call the tool makes of it, without a credential.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<Value>,
    /// The status of the answer, 200 when it is left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// The first answer of a tool that waits for long work.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub started: Option<Value>,
    /// The answer that says the long work is done.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub polled: Option<Value>,
    /// What the service sends: a value, or a text for a table and for plain text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answer: Option<Value>,
    /// The normal answer of the job.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job: Option<Value>,
    /// How many results there are in all.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<Value>,
}
