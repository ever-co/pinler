// SPDX-License-Identifier: Apache-2.0
//! `identity` in memory.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call, Nothing};
use ever_pinler_core::id::{PersonId, WorkspaceId};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_test_utils::FakeTransaction;
use time::OffsetDateTime;
use url::Url;

use crate::people::check_count;
use crate::{
    Accounts, BrowserCookies, EndedKeySession, People, PersonCard, PersonKind, RunPlace, Session,
    SessionDigest, Sessions, SignIn, SignInOffer, VisitorLimit, Visitors, WorkspaceOwner,
    no_verified_account, sign_in_is_off, visitor_workspace,
};

/// The five services of `identity` without a database. A copy shares the same people.
///
/// It starts empty: nobody is known, so every workspace of a visitor is refused until [`Self::add_person`] names its
/// visitor.
#[derive(Debug, Clone, Default)]
pub struct FakeIdentity {
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    people: BTreeMap<PersonId, PersonCard>,
    sessions: BTreeMap<SessionDigest, StoredSession>,
    browsers: BTreeMap<String, StoredSession>,
    ended_key_sessions: BTreeSet<SessionDigest>,
    places: BTreeMap<WorkspaceId, Places>,
    offer: SignInOffer,
    /// Whether the installation is reached over https, where the session cookie carries the `__Secure-` name.
    encrypted: bool,
}

#[derive(Debug, Clone, Copy)]
struct StoredSession {
    person: PersonId,
    started_at: OffsetDateTime,
    ends_at: OffsetDateTime,
}

/// What a visitor has started.
#[derive(Debug, Default)]
struct Places {
    projects: u32,
    runs: u32,
}

impl Places {
    const fn of(&mut self, limit: VisitorLimit) -> &mut u32 {
        match limit {
            VisitorLimit::Projects => &mut self.projects,
            VisitorLimit::Runs | VisitorLimit::AuditPages => &mut self.runs,
        }
    }
}

impl FakeIdentity {
    /// Nobody yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a person, or changes the one with this id. A visitor comes with a workspace in which nothing was started.
    pub fn add_person(&self, person: PersonCard) {
        let mut state = self.state();
        if matches!(person.kind, PersonKind::Visitor { .. }) {
            state.places.entry(person.own_workspace.id).or_default();
        }
        state.people.insert(person.id, person);
    }

    /// Takes a person away with their sessions, as when a visitor ended.
    pub fn remove_person(&self, person: PersonId) {
        let mut state = self.state();
        if let Some(gone) = state.people.remove(&person) {
            state.places.remove(&gone.own_workspace.id);
        }
        state.sessions.retain(|_, session| session.person != person);
        state.browsers.retain(|_, session| session.person != person);
    }

    /// Signs a person in.
    pub fn add_session(
        &self,
        digest: SessionDigest,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    ) {
        let session = StoredSession {
            person,
            started_at,
            ends_at,
        };
        self.state().sessions.insert(digest, session);
    }

    /// Signs a person in with a browser, whose session cookie then carries `value`.
    pub fn add_browser_session(
        &self,
        value: &str,
        person: PersonId,
        started_at: OffsetDateTime,
        ends_at: OffsetDateTime,
    ) {
        let session = StoredSession {
            person,
            started_at,
            ends_at,
        };
        self.state().browsers.insert(value.to_owned(), session);
    }

    /// Signs a browser out: its session cookie leads nowhere from now on.
    pub fn end_browser_session(&self, value: &str) {
        self.state().browsers.remove(value);
    }

    /// Where the installation is reached. Over https only the session cookie with the `__Secure-` name counts, which a
    /// page without encryption cannot plant; elsewhere only the plain name. Without an address, the plain name.
    pub fn set_app_address(&self, address: &Url) {
        self.state().encrypted = address.scheme() == "https";
    }

    /// Signs out.
    pub fn remove_session(&self, digest: SessionDigest) {
        self.state().sessions.remove(&digest);
    }

    /// Sets the ways into the installation. Before that none is open.
    pub fn set_offer(&self, offer: SignInOffer) {
        self.state().offer = offer;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts one more in a visitor's workspace, and one less when the transaction is undone.
    fn take(
        &self,
        workspace: WorkspaceId,
        limit: VisitorLimit,
        transaction: &dyn Transaction,
    ) -> Result<Nothing, Problem> {
        let mut state = self.state();
        let places = state.places.get_mut(&workspace);
        let count = places.map(|places| places.of(limit));
        let Some(count) = count.filter(|count| **count < limit.most()) else {
            return Err(limit.refusal());
        };
        *count += 1;
        let identity = self.clone();
        FakeTransaction::on_undo(transaction, move || {
            if let Some(places) = identity.state().places.get_mut(&workspace) {
                *places.of(limit) -= 1;
            }
        });
        Ok(Nothing {})
    }
}

#[async_trait]
impl Sessions for FakeIdentity {
    async fn find(&self, _: &Call, digest: SessionDigest) -> Answer<Option<Session>> {
        let state = self.state();
        let found = state.sessions.get(&digest).and_then(|session| {
            Some(Session {
                person: state.people.get(&session.person)?.clone(),
                started_at: session.started_at,
                ends_at: session.ends_at,
            })
        });
        Ok(found)
    }

    async fn end_key_session(&self, _: &Call, ended: EndedKeySession) -> Answer<Nothing> {
        self.state().ended_key_sessions.insert(ended.digest);
        Ok(Nothing {})
    }

    async fn key_session_has_ended(&self, _: &Call, digest: SessionDigest) -> Answer<bool> {
        Ok(self.state().ended_key_sessions.contains(&digest))
    }
}

#[async_trait]
impl People for FakeIdentity {
    async fn find(&self, _: &Call, ids: Vec<PersonId>) -> Answer<Vec<PersonCard>> {
        check_count(&ids)?;
        let state = self.state();
        let mut seen = BTreeSet::new();
        let each_once = ids.into_iter().filter(|id| seen.insert(*id));
        Ok(each_once
            .filter_map(|id| state.people.get(&id).cloned())
            .collect())
    }

    async fn owners_of(
        &self,
        _: &Call,
        workspaces: Vec<WorkspaceId>,
    ) -> Answer<Vec<WorkspaceOwner>> {
        check_count(&workspaces)?;
        let state = self.state();
        let mut seen = BTreeSet::new();
        let mut owners = Vec::new();
        for workspace in workspaces {
            if !seen.insert(workspace) {
                continue;
            }
            let its_own = |person: &&PersonCard| person.own_workspace.id == workspace;
            let found = state.people.values().filter(its_own);
            owners.extend(
                found
                    .cloned()
                    .map(|person| WorkspaceOwner { workspace, person }),
            );
        }
        Ok(owners)
    }
}

#[async_trait]
impl Visitors for FakeIdentity {
    async fn take_project(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        _: Nothing,
    ) -> Answer<Result<Nothing, Problem>> {
        let Some(workspace) = visitor_workspace(call)? else {
            return Ok(Ok(Nothing {}));
        };
        Ok(self.take(workspace, VisitorLimit::Projects, transaction))
    }

    async fn take_run(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        run: RunPlace,
    ) -> Answer<Result<Nothing, Problem>> {
        let Some(workspace) = visitor_workspace(call)? else {
            return Ok(Ok(Nothing {}));
        };
        if run.audit_pages > VisitorLimit::AuditPages.most() {
            return Ok(Err(VisitorLimit::AuditPages.refusal()));
        }
        Ok(self.take(workspace, VisitorLimit::Runs, transaction))
    }
}

#[async_trait]
impl Accounts for FakeIdentity {
    async fn verified(
        &self,
        _: &Call,
        cookies: BrowserCookies,
    ) -> Answer<Result<Session, Problem>> {
        let state = self.state();
        if !state.offer.methods.any() {
            return Ok(Err(sign_in_is_off()));
        }
        let stored = cookies
            .session(state.encrypted)
            .and_then(|value| state.browsers.get(value));
        let session = stored.and_then(|session| {
            Some(Session {
                person: state.people.get(&session.person)?.clone(),
                started_at: session.started_at,
                ends_at: session.ends_at,
            })
        });
        let verified = session.filter(|session| session.person.is_proven());
        Ok(verified.ok_or_else(no_verified_account))
    }
}

#[async_trait]
impl SignIn for FakeIdentity {
    async fn offer(&self, _: &Call, _: Nothing) -> Answer<SignInOffer> {
        Ok(self.state().offer.clone())
    }
}
