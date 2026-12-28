// SPDX-License-Identifier: Apache-2.0
//! What a module says for a feature that works with all modules and knows none of them.
//!
//! An automation can start with something any module noticed. The results page counts what any module reports. Such a
//! feature names in its own contract crate what a module may declare for it: what it says once and for all, what the
//! feature asks, and what comes back. A module that has something to say depends on that contract crate and on nothing
//! else of the feature, and when the feature is not installed, nobody asks.

use schemars::JsonSchema;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::contract::ContractRef;
use crate::name::DeclName;

/// One kind of declaration. The value is what a module says once and for all, such as the name of a start of an
/// automation and its words for a person. All three types have a JSON form with a schema, so that a program outside can
/// declare the same.
pub trait Declaration:
    std::fmt::Debug + Serialize + DeserializeOwned + JsonSchema + Send + Sync + 'static
{
    /// Its name with its major version, such as `automation.action@1`. The manifest of a module that declares one names
    /// it.
    const DECLARATION: ContractRef;

    /// What the feature asks the module, [`Nothing`](crate::contract::Nothing) where the value says everything.
    type Asked: std::fmt::Debug + Serialize + DeserializeOwned + JsonSchema + Send + Sync + 'static;

    /// What the module answers.
    type Answer: std::fmt::Debug + Serialize + DeserializeOwned + JsonSchema + Send + Sync + 'static;

    /// The name of this one, which starts with the id of its module.
    fn name(&self) -> &DeclName;

    /// What contradicts itself in it, one sentence each. The server does not start with any.
    fn problems(&self) -> Vec<String> {
        Vec::new()
    }
}
