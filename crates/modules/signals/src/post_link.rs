// SPDX-License-Identifier: Apache-2.0
//! The address of a post without the name of who wrote it.
//!
//! On many networks the address of a post begins with the handle of its writer. `data/post-links.yaml` says for each
//! network how a post is reached by its number alone. A post of another network has no address we may keep, so it is not
//! kept at all.

use schemars::JsonSchema;
use serde::Deserialize;

/// The file of this version.
pub const FILE: &str = include_str!("../data/post-links.yaml");

/// `data/post-links.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "Addresses of posts without a handle")]
pub struct PostLinks {
    /// The networks whose posts have an address without a handle.
    pub networks: Vec<Network>,
}

/// One network, or some of its hosts: a network whose hosts write their addresses in other ways stands there twice.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Network {
    /// Its name in the catalog.
    pub network: String,
    /// Its hosts, without `www.`.
    pub hosts: Vec<String>,
    /// Patterns for path and query. The group `id` is the number of the post.
    pub takes: Vec<String>,
    /// The address that is kept.
    pub gives: String,
}

impl PostLinks {
    /// Reads the file.
    ///
    /// # Errors
    ///
    /// When the text is no YAML or has a name that is not in the schema.
    pub fn read(text: &str) -> Result<Self, serde_saphyr::Error> {
        serde_saphyr::from_str(text)
    }
}
