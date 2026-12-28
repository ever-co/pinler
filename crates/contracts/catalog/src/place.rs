// SPDX-License-Identifier: Apache-2.0

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A place in a list that has several pages.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Place {
    /// The first page.
    #[default]
    First,
    /// The page that a mark of the service stands for.
    Mark(Value),
    /// The page of this number, or the one after so many rows.
    Number(u64),
    /// The page at this address.
    Address(String),
}
