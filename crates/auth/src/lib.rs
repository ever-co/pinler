// SPDX-License-Identifier: Apache-2.0
//! The caller of a request, and the seam that resolves a credential.
//!
//! The host asks a [`CredentialProvider`] before a handler runs, checks the access rule of the operation, and leaves
//! the [`Principal`] on the request. A handler takes `SignedIn`, or `Option<SignedIn>` where a caller may be
//! nobody, and never reads a credential.

mod allowance;
mod approval;
mod browser;
mod credential;
mod decide;
pub mod derive;
mod guard;
mod local;
pub mod native;
mod permits;
mod refusal;
pub mod settings;

use axum::extract::{FromRequestParts, OptionalFromRequestParts};
use axum::http::Extensions;
use axum::http::request::Parts;
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::async_trait;
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::scope::TenantScope;
use ever_pinler_http::{ApiError, ApiResult, FromBrowser, RunPass, ThroughTool};

pub use allowance::AllowanceOf;
pub use browser::{
    BrowserCredential, KEY_SESSION_COOKIE, KEY_SESSION_LIFETIME, KeySession, KeySessionSeal,
    SESSION_COOKIES, WORKSPACE_COOKIE, WORKSPACE_COOKIE_LIFETIME, chosen_workspace, keep_workspace,
};
pub use credential::Credential;
use credential::sent_by_header;
pub use decide::{Grants, decide};
pub use guard::{Guard, GuardParts};
pub use local::LocalOwner;
pub use permits::Permits;
pub use refusal::{NOT_A_MEMBER, no_credential, reconnect};

/// Finds out who calls. An installation has one: the accounts and keys of the module that owns them, or the single
/// owner of an installation without accounts.
#[async_trait]
pub trait CredentialProvider: Send + Sync {
    /// Resolves the credential of a request, if it has one. A wrong one is a problem, never a missing caller.
    ///
    /// `parts` hold one kind of credential: the cookies of a request that came through the web app
    /// ([`FromBrowser`](ever_pinler_http::FromBrowser) is in its extensions), the headers of every other one. The guard
    /// took the other kind away. The operation is in the extensions too, for a provider whose answer depends on its rule.
    ///
    /// The need [`CredentialNeed::Optional`] changes nothing here, and the guard decides what a wrong credential means for
    /// an operation that is open to everybody. A wrong key in a header stays a refusal, so whoever mistyped it finds out
    /// instead of being counted as a stranger. A session that has ended is nobody's fault, and a visitor whose browser
    /// still holds one is let in as everybody else.
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem>;

    /// Who a run of an assistant is at this moment. It has a pass of the process in place of a credential, and the pass
    /// names the person it works for: whether they still work in the workspace, and with which role, is found out here at
    /// every call, so somebody who lost a right takes it from their runs with the next one.
    ///
    /// Where nobody can work for somebody else, no run is let in.
    async fn resolve_run(&self, _pass: &RunPass) -> Result<Principal, Problem> {
        Err(no_credential())
    }

    /// Ends the key session of a browser, for every copy of its cookie. Whoever holds none has nothing to end, and so
    /// has an installation that opens no workspace with a key.
    async fn end_key_session(&self, _: &Parts) -> Result<(), Problem> {
        Ok(())
    }
}

/// Nobody has a credential here. For a server that has no accounts yet.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAccounts;

#[async_trait]
impl CredentialProvider for NoAccounts {
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        let sent = sent_by_header(&parts.headers, need);
        sent.map_or(Ok(None), |_| Err(no_credential()))
    }
}

/// The caller of an operation that needs a credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedIn(pub Principal);

impl SignedIn {
    /// The scope of everything this request reads and writes.
    #[must_use]
    pub const fn scope(&self) -> TenantScope {
        TenantScope::of(&self.0)
    }
}

impl<S: Sync> FromRequestParts<S> for SignedIn {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> ApiResult<Self> {
        let principal = parts.extensions.get::<Principal>().cloned();
        principal
            .map(Self)
            .ok_or_else(|| Problem::unauthorized("Sign in first.").into())
    }
}

impl<S: Sync> OptionalFromRequestParts<S> for SignedIn {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Option<Self>, Self::Rejection> {
        Ok(parts.extensions.get::<Principal>().cloned().map(Self))
    }
}

/// Whether a person makes this request themselves: with their own session, or on a page of the app they opened with an
/// access key. A program with a key is nobody in person, and neither is an assistant or a call of a tool, not even one
/// the chat makes with the session of the person who writes to it.
///
/// For the few changes that only a person makes. A tool that may run once a person said yes has a decision in its note
/// instead, as `docs/agent-tools.md` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InPerson(pub bool);

impl<S: Sync> FromRequestParts<S> for InPerson {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let asked = &parts.extensions;
        let actor = asked.get::<Principal>().and_then(Actor::of);
        let is_an_assistant = matches!(actor, Some(Actor::Assistant { .. }));
        let has_session = actor.is_some_and(|actor| actor.is_in_person());
        let is_a_tool = asked.get::<ThroughTool>().is_some();
        let is_here = is_at_a_page(asked) || has_session && !is_a_tool;
        Ok(Self(is_here && !is_an_assistant))
    }
}

/// Whether a request comes from a page of the app, and from no tool that runs for it.
pub(crate) fn is_at_a_page(asked: &Extensions) -> bool {
    let is_a_tool = asked.get::<ThroughTool>().is_some();
    asked.get::<FromBrowser>().is_some() && !is_a_tool
}

#[cfg(test)]
mod tests {
    use axum::http::{Request, StatusCode};
    use ever_pinler_core::id::{AssistantRunId, WorkspaceId};
    use ever_pinler_core::name::WorkspaceName;
    use ever_pinler_core::principal::{Caller, WorksFor, Workspace, WorkspaceKind};
    use ever_pinler_http::AppAddress;

    use super::*;

    fn parts() -> Parts {
        Request::new(()).into_parts().0
    }

    #[tokio::test]
    async fn a_handler_that_needs_a_caller_gets_one_or_the_answer_is_401() {
        let mut parts = parts();
        let refused = <SignedIn as FromRequestParts<()>>::from_request_parts(&mut parts, &());
        let refused = refused.await.expect_err("nobody");
        assert_eq!(refused.problem.status, StatusCode::UNAUTHORIZED);

        let workspace = Workspace {
            id: WorkspaceId(uuid::Uuid::from_u128(1)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        let caller = Caller::OperatorKey;
        parts.extensions.insert(Principal { workspace, caller });
        let found = <SignedIn as FromRequestParts<()>>::from_request_parts(&mut parts, &());
        let found = found.await.expect("a caller");
        assert_eq!(found.scope().workspace().uuid().as_u128(), 1);
    }

    #[tokio::test]
    async fn a_person_is_there_with_a_session_or_at_a_page_and_never_through_a_tool() {
        let workspace = Workspace {
            id: WorkspaceId(uuid::Uuid::from_u128(1)),
            name: WorkspaceName::from_static("acme"),
            kind: WorkspaceKind::Team,
        };
        let run = Caller::Assistant {
            assistant: None,
            run: AssistantRunId(uuid::Uuid::from_u128(2)),
            works_for: WorksFor::LocalOwner,
        };
        for (caller, at_a_page, through_a_tool, expected) in [
            (run.clone(), false, false, false),
            (run, true, false, false),
            (Caller::LocalOwner, false, false, true),
            (Caller::LocalOwner, false, true, false),
            (Caller::LocalOwner, true, true, false),
            (Caller::OperatorKey, false, false, false),
            (Caller::OperatorKey, true, false, true),
            (Caller::OperatorKey, true, true, false),
        ] {
            let mut parts = parts();
            if at_a_page {
                FromBrowser::mark(&mut parts, &AppAddress::default());
            }
            if through_a_tool {
                parts.extensions.insert(ThroughTool);
            }
            let told = format!("{caller:?}, page {at_a_page}, tool {through_a_tool}");
            let workspace = workspace.clone();
            parts.extensions.insert(Principal { workspace, caller });
            let found = InPerson::from_request_parts(&mut parts, &()).await;
            assert_eq!(found, Ok(InPerson(expected)), "{told}");
        }
    }
}
