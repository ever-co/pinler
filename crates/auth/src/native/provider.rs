// SPDX-License-Identifier: Apache-2.0
//! From a request to its caller: which credential it carries, who that lets in, and where they work.

use std::fmt;
use std::sync::Arc;

use axum::http::request::Parts;
use ever_pinler_core::access::CredentialNeed;
use ever_pinler_core::async_trait;
use ever_pinler_core::clock::Clock;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{CallId, IdGenerator};
use ever_pinler_core::principal::Principal;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::secret::Secret;
use ever_pinler_http::{FromBrowser, Operation, RunFor, RunPass};
use ever_pinler_identity_api::{EndedKeySession, PersonKind, SessionDigest};
use ever_pinler_public_links_api::LinkValue;
use time::Duration;

use super::{Keys, LinkBook, SessionCheck, WorkspaceAsk, WorkspaceChoice, links};
use crate::browser::{BrowserCredential, KeySessionSeal, key_session};
use crate::credential::{Credential, sent_by_header};
use crate::{CredentialProvider, refusal};

/// How long a request waits for the module that knows its session or its key.
const LOOKUP_WAIT: Duration = Duration::seconds(10);

/// On the request of a browser: the workspace it chose does not count, the person works in their own.
#[derive(Debug, Clone, Copy)]
pub struct InOwnWorkspace;

/// What [`NativeSignIn`] works with.
pub struct NativeParts {
    /// Keys of the operator, of the demo and of integrations.
    pub keys: Keys,
    /// Sessions of accounts and visitors.
    pub sessions: SessionCheck,
    /// The workspaces a person joined.
    pub workspaces: WorkspaceChoice,
    /// The modules that open links.
    pub links: LinkBook,
    /// Opens the key session of a browser.
    pub seal: Arc<KeySessionSeal>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// New ids.
    pub ids: Arc<dyn IdGenerator>,
}

/// Finds out who calls, on every installation with more than one owner.
pub struct NativeSignIn(NativeParts);

impl fmt::Debug for NativeSignIn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("NativeSignIn")
            .field("keys", &self.0.keys)
            .field("sessions", &self.0.sessions)
            .finish_non_exhaustive()
    }
}

/// What a request carries: a credential, and the workspace it asks for. A key has its own workspace, so the wish means
/// nothing for one.
struct Presented {
    credential: Credential,
    ask: WorkspaceAsk,
    /// The key session of a browser the key comes from.
    key_session: Option<SessionDigest>,
}

impl NativeSignIn {
    /// Of these parts.
    #[must_use]
    pub const fn new(parts: NativeParts) -> Self {
        Self(parts)
    }

    /// The credential of a request, read from the one place its way in allows: the cookies of a browser, or the headers of
    /// a program. Headers that are there and hold no credential are a refusal, except an empty one where the caller may
    /// be nobody.
    fn presented(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Presented>, Problem> {
        if parts.extensions.get::<FromBrowser>().is_some() {
            let now = self.0.clock.now();
            let found = BrowserCredential::of(&parts.headers, &self.0.seal, now);
            let choice_counts = parts.extensions.get::<InOwnWorkspace>().is_none();
            return Ok(found.map(|found| Presented {
                ask: WorkspaceAsk::of_cookie(found.chosen.as_ref().filter(|_| choice_counts)),
                credential: found.credential,
                key_session: found.key_session,
            }));
        }
        let Some(sent) = sent_by_header(&parts.headers, need) else {
            return Ok(None);
        };
        let credential = Credential::of_header(sent).ok_or_else(refusal::no_credential)?;
        let ask = WorkspaceAsk::of_header(&parts.headers);
        Ok(Some(Presented {
            credential,
            ask,
            key_session: None,
        }))
    }

    fn call(&self) -> Call {
        let deadline = self.0.clock.now() + LOOKUP_WAIT;
        Call::new(CallId::new(self.0.ids.as_ref()), deadline)
    }

    /// Whether the key comes from a key session that somebody signed out of. As long as nobody can say, nobody gets in.
    async fn has_signed_out(&self, session: Option<SessionDigest>) -> Result<bool, Problem> {
        let Some(digest) = session else {
            return Ok(false);
        };
        let call = self.call();
        let ended = self.0.sessions.key_session_has_ended(&call, digest).await;
        answered(ended, "key session")
    }

    async fn by_key(&self, key: &Secret) -> Result<Principal, Problem> {
        let now = self.0.clock.now();
        let found = self.0.keys.check(&self.call(), key, now).await;
        answered(found, "key")?.ok_or_else(refusal::no_credential)
    }

    async fn by_session(
        &self,
        value: &Secret,
        ask: &WorkspaceAsk,
        account_to: Option<&str>,
    ) -> Result<Principal, Problem> {
        let call = self.call();
        let found = self
            .0
            .sessions
            .check(&call, value, self.0.clock.now())
            .await;
        let session = answered(found, "session")?.ok_or_else(refusal::no_credential)?;
        // A visitor reads that an account is needed before anything about the workspace they name.
        let is_visitor = matches!(session.person.kind, PersonKind::Visitor { .. });
        if let Some(action) = account_to.filter(|_| is_visitor) {
            return Err(refusal::account_required(action));
        }
        let placed = self.0.workspaces.principal(&call, &session, ask).await;
        answered(placed, "membership")?.map_err(refusal::workspace)
    }
}

#[async_trait]
impl CredentialProvider for NativeSignIn {
    async fn resolve(
        &self,
        parts: &Parts,
        need: &CredentialNeed,
    ) -> Result<Option<Principal>, Problem> {
        if let CredentialNeed::PublicLink(kind) = need {
            // A key sent to a link route never reaches the module that opens the link.
            let sent = links::sent(&parts.headers);
            let value = LinkValue::new(if self.0.keys.knows(sent) { "" } else { sent });
            let opened = self.0.links.open(&self.call(), kind, value).await;
            return answered(opened, "link")?.map(Some);
        }
        let Some(presented) = self.presented(parts, need)? else {
            return Ok(None);
        };
        // An ended session is nobody's fault, so it counts as none, like one whose time is over.
        if self.has_signed_out(presented.key_session).await? {
            return Ok(None);
        }
        let ask = presented.ask;
        let found = match presented.credential {
            Credential::Key(key) => self.by_key(&key).await,
            Credential::Session(value) => {
                let operation = parts.extensions.get::<Arc<Operation>>();
                let rule = operation.map(|operation| &operation.policy.access);
                let account_to = rule.and_then(|rule| rule.account_required.as_deref());
                self.by_session(&value, &ask, account_to).await
            }
        };
        found.map(Some)
    }

    async fn resolve_run(&self, pass: &RunPass) -> Result<Principal, Problem> {
        let RunFor::Person(person) = pass.works_for() else {
            return Err(refusal::no_credential());
        };
        let workspaces = &self.0.workspaces;
        let call = self.call();
        let placed = workspaces.member(&call, person, pass.workspace()).await;
        let placed = answered(placed, "membership")?;
        let (workspace, works_for) = placed.map_err(refusal::workspace)?;
        Ok(pass.caller(workspace, works_for))
    }

    async fn end_key_session(&self, parts: &Parts) -> Result<(), Problem> {
        let now = self.0.clock.now();
        let Some(session) = key_session(&parts.headers, &self.0.seal, now) else {
            return Ok(());
        };
        let ended = EndedKeySession {
            digest: session.digest,
            ends_at: session.ends_at,
        };
        let ended = self.0.sessions.end_key_session(&self.call(), ended).await;
        answered(ended, "key session")
    }
}

/// The answer of a store. One that does not answer says nothing about the credential, so nobody is told that theirs is
/// wrong.
fn answered<T>(answer: Answer<T>, looked_up: &'static str) -> Result<T, Problem> {
    answer.map_err(|error| {
        tracing::error!(looked_up, code = %error.code, error = %error.log, "a credential could not be looked up");
        refusal::sign_in_unavailable()
    })
}
