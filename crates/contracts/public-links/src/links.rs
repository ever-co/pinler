// SPDX-License-Identifier: Apache-2.0
//! The question of the guard to the module of a link.

use std::fmt;

use ever_pinler_core::contract;
use ever_pinler_core::contract::Nothing;
use ever_pinler_core::name::LinkKind;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// What a link carries, as the caller sent it. It is a credential, so it is never printed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
pub struct LinkValue(String);

impl LinkValue {
    /// The value as it came.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The value, for the module that compares it with its own.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for LinkValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("LinkValue(..)")
    }
}

/// A link of one kind, to be opened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LinkAsked {
    /// The kind the route is for.
    pub kind: LinkKind,
    /// What the caller sent. Empty when they sent nothing.
    pub value: LinkValue,
}

/// What a link opens: one record, in its workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Linked {
    /// The workspace of the record.
    pub workspace: Workspace,
    /// The record, the only one the caller may read.
    pub record: Uuid,
}

contract! {
    /// The links a module hands out. Every module that hands out links offers this, for its own kinds.
    pub trait PublicLinks = "public-links.open" @ 1, Contribution {
        /// The kinds of link this module opens.
        fn kinds(Nothing) -> Vec<LinkKind> as "kinds", resend Safe;
        /// What a link opens, or the refusal of the module, with 404, for a link that is missing, wrong, ended or
        /// replaced.
        fn open(LinkAsked) -> Result<Linked, Problem> as "open", resend Safe;
    }
}
