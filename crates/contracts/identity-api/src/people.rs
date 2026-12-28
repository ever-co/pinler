// SPDX-License-Identifier: Apache-2.0
//! The people of the installation.

use ever_pinler_core::contract;
use ever_pinler_core::contract::{Answer, CallError};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// How many ids one question may carry.
pub const MAX_IDS: usize = 100;

/// Refuses a question with more than [`MAX_IDS`] ids. Whoever implements a service asks this first.
pub fn check_count<T>(ids: &[T]) -> Answer<()> {
    if ids.len() <= MAX_IDS {
        return Ok(());
    }
    let log = format!("{} ids, and at most {MAX_IDS} are answered", ids.len());
    Err(CallError::permanent("too_many", log))
}

/// Whether a person has an account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PersonKind {
    /// Signed up.
    Account {
        /// Whether the address is known to be theirs.
        email_proven: bool,
    },
    /// Started without an account.
    Visitor {
        /// When the person and the workspace are erased, unless they sign up before.
        #[serde(with = "time::serde::rfc3339")]
        #[schemars(with = "String", extend("format" = "date-time"))]
        ends_at: OffsetDateTime,
    },
}

/// What other modules may know of a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PersonCard {
    /// The person.
    pub id: PersonId,
    /// How they are called.
    pub name: String,
    /// Their address. A visitor has none.
    pub email: Option<String>,
    /// With an account or without.
    pub kind: PersonKind,
    /// The workspace that belongs to them: a personal one, the one of a visitor, or the one the operator bound them to.
    pub own_workspace: Workspace,
}

impl PersonCard {
    /// Whether the address is known to be theirs. Never for a visitor.
    #[must_use]
    pub const fn is_proven(&self) -> bool {
        matches!(self.kind, PersonKind::Account { email_proven: true })
    }
}

/// A person to whom a workspace belongs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkspaceOwner {
    /// The workspace.
    pub workspace: WorkspaceId,
    /// Its owner.
    pub person: PersonCard,
}

contract! {
    /// Names, addresses and the workspaces that belong to people.
    pub trait People = "identity.people" @ 1, Service {
        /// The people with these ids, at most [`MAX_IDS`], in the same order and each one once. An id nobody has is left
        /// out.
        fn find(Vec<PersonId>) -> Vec<PersonCard> as "find", resend Safe;
        /// Who these workspaces belong to, at most [`MAX_IDS`], in the same order. The operator may have bound several
        /// people to one; they are ordered by id. A workspace without an owner is left out.
        fn owners_of(Vec<WorkspaceId>) -> Vec<WorkspaceOwner> as "owners-of", resend Safe;
    }
}
