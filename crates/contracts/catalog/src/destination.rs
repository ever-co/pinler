// SPDX-License-Identifier: Apache-2.0

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// A place a product can be listed. The part that submits reads the rest of the file itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    /// Its name in the catalog, for example `directory:example`.
    pub id: String,
    /// The kind of place: a list, a registry, a directory or a launch platform.
    pub kind: String,
    /// What people call it.
    pub name: String,
    /// Its page.
    pub url: String,
    /// What it is about.
    pub topics: Vec<String>,
    /// The kinds of product it takes.
    pub accepts: Vec<String>,
    /// How a product gets in.
    pub method: String,
    /// How much of that can be done without a person.
    pub automation: String,
    /// Everything else the file says.
    #[serde(flatten)]
    pub more: Map<String, Value>,
}
