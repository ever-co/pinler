// SPDX-License-Identifier: Apache-2.0
//! `subscribers` in memory.

mod signup;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::language::Language;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, FakeTransaction, TEST_NOW};

use crate::consent::at_most_500;
use crate::{
    AskProofs, AskRecipients, Audience, AudienceId, AudiencePurpose, ConsentProof, ConsentText,
    Join, ListAudiences, MayGet, Membership, MembershipId, MembershipState, NoConsent, ProofFor,
    RecipientPage, StillHold, SubscriberAudiences, SubscriberConsent, Withdraw, audience_not_found,
    membership_not_found,
};

#[derive(Debug, Clone)]
struct AudienceRow {
    workspace: WorkspaceId,
    project: ProjectId,
    audience: Audience,
}

#[derive(Debug, Clone, Default)]
struct State {
    audiences: Vec<AudienceRow>,
    /// In the order people joined.
    members: Vec<(WorkspaceId, Membership)>,
    withdrawn: Vec<Withdraw>,
    /// In the order they were approved.
    texts: Vec<(AudienceId, ConsentText)>,
    joined: Vec<(WorkspaceId, Join)>,
}

/// The audiences without a database. A copy shares the same people.
#[derive(Debug, Clone, Default)]
pub struct FakeSubscribers {
    state: Arc<Mutex<State>>,
}

impl FakeSubscribers {
    /// Makes an audience that people can join.
    pub fn add_audience(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        name: &str,
    ) -> AudienceId {
        let mut state = self.state();
        let count = state.audiences.len() as u64;
        let id = AudienceId(CountedIds::nth(0xA0D_0000 + count));
        state.audiences.push(AudienceRow {
            workspace,
            project,
            audience: Audience {
                id,
                name: name.to_owned(),
                purpose: AudiencePurpose::Newsletter,
                open: true,
                subscribed: 0,
            },
        });
        id
    }

    /// From now on nobody can join this audience. Whoever is in it stays.
    pub fn close(&self, audience: AudienceId) {
        for row in &mut self.state().audiences {
            if row.audience.id == audience {
                row.audience.open = false;
            }
        }
    }

    /// Puts somebody into an audience, or changes where they stand, since [`TEST_NOW`].
    pub fn put(
        &self,
        audience: AudienceId,
        contact: ContactId,
        state: MembershipState,
        language: Option<Language>,
    ) -> MembershipId {
        let mut rows = self.state();
        let mut members = rows.members.iter_mut();
        let known = members.find(|(_, one)| one.audience == audience && one.contact == contact);
        if let Some((_, known)) = known {
            known.state = state;
            known.language = language;
            return known.id;
        }
        let mut audiences = rows.audiences.iter();
        let row = audiences.find(|row| row.audience.id == audience);
        let workspace = row.expect("an audience of this fake").workspace;
        let count = rows.members.len() as u64;
        let id = MembershipId(CountedIds::nth(0x3E3_0000 + count));
        let membership = Membership {
            id,
            audience,
            contact,
            state,
            language,
            since: TEST_NOW,
        };
        rows.members.push((workspace, membership));
        id
    }

    /// Every word to leave that changed something, in order.
    #[must_use]
    pub fn withdrawn(&self) -> Vec<Withdraw> {
        self.state().withdrawn.clone()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn has(&self, workspace: WorkspaceId, project: ProjectId, audience: AudienceId) -> bool {
        let is_it = |row: &AudienceRow| {
            let place = (row.workspace, row.project, row.audience.id);
            place == (workspace, project, audience)
        };
        self.audiences.iter().any(is_it)
    }

    fn members_of(
        &self,
        workspace: WorkspaceId,
        audience: AudienceId,
    ) -> impl Iterator<Item = &Membership> {
        let own = self.members.iter();
        let own = own.filter(move |(owner, one)| *owner == workspace && one.audience == audience);
        own.map(|(_, one)| one)
    }

    fn proof(
        &self,
        workspace: WorkspaceId,
        project: ProjectId,
        audience: AudienceId,
        contact: ContactId,
    ) -> Result<ConsentProof, NoConsent> {
        let mut members = self.members_of(workspace, audience);
        let member = members.find(|one| one.contact == contact);
        let member = member.ok_or(NoConsent::NotOnList)?;
        ConsentProof::issue(project, member)
    }

    /// Why this proof holds no more.
    fn ended(&self, workspace: WorkspaceId, proof: &ConsentProof) -> Option<NoConsent> {
        if !self.has(workspace, proof.project(), proof.audience()) {
            return Some(NoConsent::NotOnList);
        }
        let mut members = self.members_of(workspace, proof.audience());
        let is_theirs =
            |one: &&Membership| one.id == proof.membership() && one.contact == proof.contact();
        let Some(member) = members.find(is_theirs) else {
            return Some(NoConsent::NotOnList);
        };
        member.state.missing()
    }
}

#[async_trait]
impl SubscriberConsent for FakeSubscribers {
    async fn proofs(
        &self,
        call: &Call,
        asked: AskProofs,
    ) -> Answer<Result<Vec<ProofFor>, Problem>> {
        let workspace = call.scope()?.workspace();
        at_most_500(asked.contacts.len())?;
        let state = self.state();
        let AskProofs {
            project,
            audience,
            contacts,
        } = asked;
        if !state.has(workspace, project, audience) {
            return Ok(Err(audience_not_found()));
        }
        let of_one = |contact| {
            let proof = state.proof(workspace, project, audience, contact);
            let answer = proof.map_or_else(MayGet::No, MayGet::Yes);
            ProofFor { contact, answer }
        };
        Ok(Ok(contacts.into_iter().map(of_one).collect()))
    }

    async fn still_holds(&self, call: &Call, held: StillHold) -> Answer<Vec<Option<NoConsent>>> {
        let workspace = call.scope()?.workspace();
        at_most_500(held.proofs.len())?;
        let state = self.state();
        let proofs = held.proofs.iter();
        Ok(proofs.map(|proof| state.ended(workspace, proof)).collect())
    }

    async fn withdraw(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        withdraw: Withdraw,
    ) -> Answer<Result<Membership, Problem>> {
        let workspace = call.scope()?.workspace();
        let mut state = self.state();
        let before = state.clone();
        let mut members = state.members.iter_mut();
        let member =
            members.find(|(owner, one)| *owner == workspace && one.id == withdraw.membership);
        let Some((_, member)) = member else {
            return Ok(Err(membership_not_found()));
        };
        let has_left = matches!(
            member.state,
            MembershipState::Unsubscribed | MembershipState::Complained
        );
        if has_left || withdraw.at < member.since {
            return Ok(Ok(member.clone()));
        }
        member.state = MembershipState::Unsubscribed;
        member.since = withdraw.at;
        let left = member.clone();
        state.withdrawn.push(withdraw);
        let shared = Arc::clone(&self.state);
        FakeTransaction::on_undo(transaction, move || {
            *shared.lock().unwrap_or_else(PoisonError::into_inner) = before;
        });
        Ok(Ok(left))
    }
}

#[async_trait]
impl SubscriberAudiences for FakeSubscribers {
    async fn list(&self, call: &Call, wanted: ListAudiences) -> Answer<Vec<Audience>> {
        let workspace = call.scope()?.workspace();
        let state = self.state();
        let rows = state.audiences.iter();
        let own = rows.filter(|row| (row.workspace, row.project) == (workspace, wanted.project));
        let counted = own.map(|row| {
            let members = state.members_of(workspace, row.audience.id);
            let subscribed = members.filter(|one| one.state == MembershipState::Subscribed);
            Audience {
                subscribed: subscribed.count() as u64,
                ..row.audience.clone()
            }
        });
        let mut audiences: Vec<Audience> = counted.collect();
        audiences.sort_by(|one, other| one.name.cmp(&other.name));
        Ok(audiences)
    }

    async fn recipients(
        &self,
        call: &Call,
        asked: AskRecipients,
    ) -> Answer<Result<RecipientPage, Problem>> {
        let workspace = call.scope()?.workspace();
        let limit = usize::from(asked.limit.max(1));
        at_most_500(limit)?;
        let state = self.state();
        if !state.has(workspace, asked.project, asked.audience) {
            return Ok(Err(audience_not_found()));
        }
        let members = state.members_of(workspace, asked.audience);
        let after = members.filter(|one| asked.after.is_none_or(|last| one.id > last));
        let mut proofs = after.filter_map(|one| ConsentProof::issue(asked.project, one).ok());
        let page: Vec<ConsentProof> = proofs.by_ref().take(limit).collect();
        let is_last = proofs.next().is_none();
        let last = page.last().map(ConsentProof::membership);
        let next = last.filter(|_| !is_last);
        Ok(Ok(RecipientPage { proofs: page, next }))
    }
}
