// SPDX-License-Identifier: Apache-2.0
//! The workspace a person works in, and their role there: their own unless they name one they joined.

use std::fmt;
use std::sync::Arc;

use axum::http::{HeaderMap, HeaderName};
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::name::WorkspaceName;
use ever_pinler_core::principal::{
    Caller, Person, Principal, Role, WorksFor, Workspace, WorkspaceKind,
};
use ever_pinler_identity_api::{PersonKind, Session};
use ever_pinler_workspaces_api::Memberships;

/// The header in which a program names the workspace it works in.
pub const WORKSPACE_HEADER: HeaderName = HeaderName::from_static("x-pinler-workspace");

/// The workspace a request asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceAsk {
    /// None: the person works in their own.
    Own,
    /// One, by its name.
    Named(WorkspaceName),
    /// A header that is empty, sent more than once, or that names no workspace.
    Malformed,
}

impl WorkspaceAsk {
    /// What the workspace header of a request asks for.
    #[must_use]
    pub fn of_header(headers: &HeaderMap) -> Self {
        let mut sent = headers.get_all(WORKSPACE_HEADER).iter();
        let Some(first) = sent.next() else {
            return Self::Own;
        };
        if sent.next().is_some() {
            return Self::Malformed;
        }
        let text = first.to_str().ok();
        let name = text.and_then(|text| WorkspaceName::parse(text).ok());
        name.map_or(Self::Malformed, Self::Named)
    }

    /// What the workspace cookie of a browser asks for. The cookie is a wish: without a name it asks for nothing.
    #[must_use]
    pub fn of_cookie(chosen: Option<&WorkspaceName>) -> Self {
        chosen.cloned().map_or(Self::Own, Self::Named)
    }
}

/// Why the workspace a request asks for is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceRefusal {
    /// 400: the header does not name one workspace.
    Malformed,
    /// 403: the person has not joined it, or it is no longer there.
    NotJoined,
}

impl WorkspaceRefusal {
    /// The sentence of the old server.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::Malformed => "The workspace header must name one workspace.",
            Self::NotJoined => "You are not a member of this workspace.",
        }
    }
}

/// Places the person of a session in the workspace the request asks for.
#[derive(Clone)]
pub struct WorkspaceChoice {
    memberships: Arc<dyn Memberships>,
}

impl fmt::Debug for WorkspaceChoice {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("WorkspaceChoice")
    }
}

impl WorkspaceChoice {
    /// Choices checked against the members of each workspace.
    #[must_use]
    pub fn new(memberships: Arc<dyn Memberships>) -> Self {
        Self { memberships }
    }

    /// The caller of a session, in the workspace the request asks for. Their own workspace needs no read and makes them
    /// its owner. Another one must be among the workspaces they joined, with the role they have there.
    pub async fn principal(
        &self,
        call: &Call,
        session: &Session,
        ask: &WorkspaceAsk,
    ) -> Answer<Result<Principal, WorkspaceRefusal>> {
        let own = &session.person.own_workspace;
        let named = match ask {
            WorkspaceAsk::Own => return Ok(Ok(principal_of(session, own.clone(), Role::Owner))),
            WorkspaceAsk::Malformed => return Ok(Err(WorkspaceRefusal::Malformed)),
            WorkspaceAsk::Named(name) => name,
        };
        if *named == own.name {
            return Ok(Ok(principal_of(session, own.clone(), Role::Owner)));
        }
        let joined = self
            .memberships
            .workspaces_of(call, session.person.id)
            .await?;
        let found = joined.into_iter().find(|one| one.workspace.name == *named);
        let placed = found.map(|one| principal_of(session, one.workspace, one.role));
        Ok(placed.ok_or(WorkspaceRefusal::NotJoined))
    }

    /// Somebody in one of their workspaces, for a run that works for them while they are away. Whoever left it, and whoever
    /// is no longer there at all, is refused.
    pub async fn member(
        &self,
        call: &Call,
        person: PersonId,
        workspace: WorkspaceId,
    ) -> Answer<Result<(Workspace, WorksFor), WorkspaceRefusal>> {
        let theirs = self.memberships.workspaces_of(call, person).await?;
        // Their own comes first, and says whether they have an account.
        let own = theirs.first().map(|one| one.workspace.clone());
        let found = theirs.into_iter().find(|one| one.workspace.id == workspace);
        let (Some(own), Some(found)) = (own, found) else {
            return Ok(Err(WorkspaceRefusal::NotJoined));
        };
        let person = Person {
            id: person,
            own_workspace: own.id,
            role: found.role,
        };
        let works_for = match own.kind {
            WorkspaceKind::Visitor => WorksFor::Visitor(person),
            _ => WorksFor::Account(person),
        };
        Ok(Ok((found.workspace, works_for)))
    }
}

fn principal_of(session: &Session, workspace: Workspace, role: Role) -> Principal {
    let card = &session.person;
    let person = Person {
        id: card.id,
        own_workspace: card.own_workspace.id,
        role,
    };
    let caller = match card.kind {
        PersonKind::Visitor { ends_at } => Caller::Visitor {
            person,
            expires_at: Some(ends_at),
        },
        PersonKind::Account { .. } => Caller::Account(person),
    };
    Principal { workspace, caller }
}
