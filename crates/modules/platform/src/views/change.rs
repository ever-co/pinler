// SPDX-License-Identifier: Apache-2.0
//! What an owner sends to change a part.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};
use utoipa::ToSchema;
use utoipa::openapi::schema::Type;
use utoipa::openapi::{RefOr, Schema};

use crate::views::plugin::{map_of, settings_schema};

/// Whether a part is on.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SwitchPart {
    /// Whether it is on from now.
    pub(crate) on: bool,
}

/// Every setting of a plugin. One that is missing goes back to its default.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveSettings {
    /// The values by the names of the fields.
    #[schema(schema_with = settings_schema)]
    pub(crate) settings: Map<String, Value>,
}

/// Fields of an account to change. One that is not named keeps its value, and null empties one. It holds secrets, so it
/// cannot be printed.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveAccount {
    /// The values by the names of the fields.
    #[schema(schema_with = account_schema)]
    pub(crate) fields: BTreeMap<String, Option<String>>,
}

/// An account of a plugin beside the first one: what a person recognises it by, and fields to change. A field that is
/// not named keeps its value, and null empties one. It holds secrets, so it cannot be printed.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct SaveMoreAccount {
    /// What a person recognises it by, such as the name of a client.
    pub(crate) label: String,
    /// The values by the names of the fields.
    #[schema(schema_with = account_schema)]
    pub(crate) fields: BTreeMap<String, Option<String>>,
}

fn account_schema() -> RefOr<Schema> {
    map_of([Type::String, Type::Null])
}
