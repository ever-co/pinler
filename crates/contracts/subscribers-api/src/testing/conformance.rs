// SPDX-License-Identifier: Apache-2.0
//! What every implementation of this contract holds to. The module and the fake run the same suite:
//!
//! ```ignore
//! #[tokio::test]
//! async fn only_somebody_who_agreed_gets_mail() {
//!     conformance::proving(&ModuleBench::new().await).await;
//! }
//! ```
//!
//! Each function wants a bench of its own, without any audience.

use std::sync::Arc;

use async_trait::async_trait;
use ever_pinler_core::actor::Actor;
use ever_pinler_core::contract::Call;
use ever_pinler_core::id::ContactId;
use ever_pinler_core::language::Language;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{CountedIds, TEST_NOW, Transactions, call_in, two_workspaces};
use time::Duration;

use crate::{
    AskProofs, AskRecipients, AudienceId, ConsentProof, ListAudiences, MAX_PEOPLE, MayGet,
    Membership, MembershipId, MembershipState, NoConsent, StillHold, SubscriberAudiences,
    SubscriberConsent, Withdraw, WithdrawnHow, audience_not_found, membership_not_found,
};

/// Every state in which nobody gets mail, with its reason.
const WITHOUT_MAIL: [(MembershipState, NoConsent); 6] = [
    (MembershipState::Pending, NoConsent::WaitingToConfirm),
    (MembershipState::Unsubscribed, NoConsent::Left),
    (MembershipState::Bounced, NoConsent::Bounced),
    (MembershipState::Complained, NoConsent::Complained),
    (MembershipState::Archived, NoConsent::Archived),
    (MembershipState::Ineligible, NoConsent::NoUsableConsent),
];

/// What a suite needs of the thing it tests: its services, and what stands around them.
#[async_trait]
pub trait Bench: Transactions {
    /// The service that answers who agreed.
    fn consent(&self) -> Arc<dyn SubscriberConsent>;

    /// The service that lists audiences and their people.
    fn audiences(&self) -> Arc<dyn SubscriberAudiences>;

    /// Makes a project in this workspace, and the workspace when it is not there.
    async fn add_project(&self, workspace: &Workspace) -> ProjectId;

    /// Makes an audience people can join.
    async fn add_audience(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        name: &str,
    ) -> AudienceId;

    /// Closes an audience, so that nobody can join it any more.
    async fn close(&self, workspace: &Workspace, audience: AudienceId);

    /// Puts the person with this number into an audience since [`TEST_NOW`], or changes where they stand. The same number is
    /// the same person.
    async fn put(
        &self,
        workspace: &Workspace,
        audience: AudienceId,
        person: u64,
        state: MembershipState,
        language: Option<Language>,
    ) -> Membership;
}

/// An audience of Acme, with what the steps below need.
struct Desk<'a, B> {
    bench: &'a B,
    consent: Arc<dyn SubscriberConsent>,
    acme: Workspace,
    birch: Workspace,
    project: ProjectId,
    news: AudienceId,
    call: Call,
}

impl<'a, B: Bench> Desk<'a, B> {
    async fn new(bench: &'a B) -> Self {
        let [acme, birch] = two_workspaces();
        let project = bench.add_project(&acme).await;
        Self {
            bench,
            consent: bench.consent(),
            project,
            news: bench.add_audience(&acme, project, "Product news").await,
            call: call_in(&acme),
            acme,
            birch,
        }
    }

    async fn put(&self, person: u64, state: MembershipState) -> Membership {
        let bench = self.bench;
        bench.put(&self.acme, self.news, person, state, None).await
    }

    async fn asked(
        &self,
        project: ProjectId,
        audience: AudienceId,
        contacts: Vec<ContactId>,
    ) -> Result<Vec<MayGet>, Problem> {
        let asked = AskProofs {
            project,
            audience,
            contacts: contacts.clone(),
        };
        let found = self.consent.proofs(&self.call, asked).await;
        let found = found.expect("an answer")?;
        let named: Vec<ContactId> = found.iter().map(|one| one.contact).collect();
        assert_eq!(named, contacts, "one answer for each, in their order");
        Ok(found.into_iter().map(|one| one.answer).collect())
    }

    async fn proof(&self, contact: ContactId) -> Result<ConsentProof, NoConsent> {
        let found = self.asked(self.project, self.news, vec![contact]).await;
        match found.expect("the audience").remove(0) {
            MayGet::Yes(proof) => Ok(proof),
            MayGet::No(missing) => Err(missing),
        }
    }

    async fn holds(&self, call: &Call, proofs: Vec<ConsentProof>) -> Vec<Option<NoConsent>> {
        let held = self.consent.still_holds(call, StillHold { proofs }).await;
        held.expect("an answer")
    }

    async fn withdraw(&self, call: &Call, word: Withdraw) -> Result<Membership, Problem> {
        let transaction = self.bench.begin(self.acme.id).await;
        let left = self.consent.withdraw(call, &transaction, word).await;
        self.bench.keep(transaction).await;
        left.expect("an answer")
    }

    async fn page(&self, after: Option<MembershipId>, limit: u16) -> crate::RecipientPage {
        let asked = AskRecipients {
            project: self.project,
            audience: self.news,
            after,
            limit,
        };
        let audiences = self.bench.audiences();
        let page = audiences.recipients(&self.call, asked).await;
        page.expect("an answer").expect("the audience")
    }
}

/// The word of somebody who leaves an hour after they joined.
fn leaves(member: &Membership) -> Withdraw {
    Withdraw {
        membership: member.id,
        at: TEST_NOW + Duration::HOUR,
        how: WithdrawnHow::Link,
        visit: None,
        reason: Some("Too many mails".to_owned()),
        actor: Actor::LocalOwner,
    }
}

/// Only somebody who is subscribed has a proof. Everybody else has a reason.
pub async fn proving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let german = Language::parse("de").expect("a language");
    let state = MembershipState::Subscribed;
    let ines = bench.put(&desk.acme, desk.news, 1, state, Some(german.clone()));
    let ines = ines.await;
    let proof = desk.proof(ines.contact).await.expect("a proof");
    let named = (proof.project(), proof.audience(), proof.membership());
    assert_eq!(named, (desk.project, desk.news, ines.id));
    assert_eq!((proof.contact(), proof.since()), (ines.contact, ines.since));
    assert_eq!(proof.language(), Some(&german), "the one they chose here");

    let mut people = Vec::new();
    let mut expected = Vec::new();
    for (number, (state, reason)) in (2..).zip(WITHOUT_MAIL) {
        people.push(desk.put(number, state).await.contact);
        expected.push(MayGet::No(reason));
    }
    people.push(ContactId(CountedIds::nth(0xF_FFFF)));
    expected.push(MayGet::No(NoConsent::NotOnList));
    people.push(ines.contact);
    expected.push(MayGet::Yes(proof));
    let found = desk.asked(desk.project, desk.news, people).await;
    assert_eq!(found, Ok(expected));

    let betas = bench.add_audience(&desk.acme, desk.project, "Betas").await;
    let found = desk.asked(desk.project, betas, vec![ines.contact]).await;
    let never = MayGet::No(NoConsent::NotOnList);
    assert_eq!(found, Ok(vec![never]), "a yes is for one audience");
    let other = bench.add_project(&desk.acme).await;
    let found = desk.asked(other, desk.news, vec![ines.contact]).await;
    assert_eq!(found, Err(audience_not_found()), "of another project");
    let crowd = AskProofs {
        project: desk.project,
        audience: desk.news,
        contacts: vec![ines.contact; MAX_PEOPLE + 1],
    };
    let refused = desk.consent.proofs(&desk.call, crowd).await;
    assert_eq!(refused.expect_err("too many").code, "too_many");
}

/// A proof that ended between two calls is answered with its reason.
pub async fn holding(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.put(1, MembershipState::Subscribed).await;
    let tom = desk.put(2, MembershipState::Subscribed).await;
    let of_ines = desk.proof(ines.contact).await.expect("a proof");
    let of_tom = desk.proof(tom.contact).await.expect("a proof");
    let both = || vec![of_tom.clone(), of_ines.clone()];
    assert_eq!(desk.holds(&desk.call, both()).await, [None, None]);
    for (state, reason) in WITHOUT_MAIL {
        desk.put(1, state).await;
        let held = desk.holds(&desk.call, both()).await;
        assert_eq!(held, [None, Some(reason)], "{state:?}");
    }
    let of_nobody = Membership {
        contact: tom.contact,
        ..ines.clone()
    };
    let made = ConsentProof::issue(desk.project, &of_nobody).expect("a proof");
    let elsewhere = bench.add_project(&desk.acme).await;
    let moved = ConsentProof::issue(elsewhere, &tom).expect("a proof");
    let held = desk.holds(&desk.call, vec![made, moved]).await;
    let never = Some(NoConsent::NotOnList);
    assert_eq!(held, [never, never], "nobody issued these two");
}

/// Somebody who leaves gets no more mail, however often and whenever they say it.
pub async fn leaving(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.put(1, MembershipState::Subscribed).await;
    let transaction = bench.begin(desk.acme.id).await;
    let consent = &desk.consent;
    let left = consent.withdraw(&desk.call, &transaction, leaves(&ines));
    left.await.expect("an answer").expect("their membership");
    bench.undo(transaction).await;
    assert!(desk.proof(ines.contact).await.is_ok(), "it was undone");

    let older = Withdraw {
        at: TEST_NOW - Duration::DAY,
        ..leaves(&ines)
    };
    let stays = desk.withdraw(&desk.call, older).await;
    assert_eq!(stays, Ok(ines.clone()), "they joined after that word");
    let left = desk.withdraw(&desk.call, leaves(&ines)).await;
    let left = left.expect("their membership");
    let now = (left.id, left.state, left.since);
    let expected = MembershipState::Unsubscribed;
    assert_eq!(now, (ines.id, expected, TEST_NOW + Duration::HOUR));
    assert_eq!(desk.proof(ines.contact).await, Err(NoConsent::Left));
    let again = Withdraw {
        at: TEST_NOW + Duration::DAY,
        ..leaves(&ines)
    };
    let again = desk.withdraw(&desk.call, again).await;
    assert_eq!(again, Ok(left), "the second word changes nothing");

    let tom = desk.put(2, MembershipState::Complained).await;
    let stays = desk.withdraw(&desk.call, leaves(&tom)).await;
    assert_eq!(stays, Ok(tom), "a complaint weighs more");
    let sam = desk.put(3, MembershipState::Pending).await;
    let left = desk.withdraw(&desk.call, leaves(&sam)).await;
    assert_eq!(left.expect("their membership").state, expected);
    let nobody = Withdraw {
        membership: MembershipId(CountedIds::nth(0xF_FFFF)),
        ..leaves(&sam)
    };
    let refused = desk.withdraw(&desk.call, nobody).await;
    assert_eq!(refused, Err(membership_not_found()));
}

/// The people of an audience come page by page, nobody twice, and only those who agreed.
pub async fn listing(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let betas = bench.add_audience(&desk.acme, desk.project, "Betas").await;
    bench.close(&desk.acme, betas).await;
    let mut subscribed = Vec::new();
    for person in 1..=5 {
        let member = desk.put(person, MembershipState::Subscribed).await;
        subscribed.push(member.contact);
        desk.put(person + 10, MembershipState::Unsubscribed).await;
    }
    let wanted = ListAudiences {
        project: desk.project,
    };
    let audiences = bench.audiences();
    let found = audiences.list(&desk.call, wanted).await.expect("an answer");
    let found = found.into_iter();
    let found: Vec<_> = found
        .map(|one| (one.name, one.open, one.subscribed))
        .collect();
    let expected = [("Betas", false, 0), ("Product news", true, 5)];
    assert_eq!(
        found,
        expected.map(|(name, open, count)| (name.to_owned(), open, count))
    );

    let first = desk.page(None, 2).await;
    assert_eq!(first.proofs.len(), 2);
    subscribed.push(desk.put(6, MembershipState::Subscribed).await.contact);
    let second = desk.page(first.next, 2).await;
    let third = desk.page(second.next, 2).await;
    assert_eq!(third.next, None, "the last page says so");
    let pages = [first, second, third].into_iter();
    let everybody = pages.flat_map(|page| page.proofs);
    let everybody: Vec<ContactId> = everybody.map(|proof| proof.contact()).collect();
    assert_eq!(everybody, subscribed);
    let other = AskRecipients {
        project: bench.add_project(&desk.acme).await,
        audience: desk.news,
        after: None,
        limit: 2,
    };
    let refused = audiences.recipients(&desk.call, other).await;
    assert_eq!(refused, Ok(Err(audience_not_found())));
}

/// Another workspace learns nothing of these people and changes nobody.
pub async fn keeping_apart(bench: &impl Bench) {
    let desk = Desk::new(bench).await;
    let ines = desk.put(1, MembershipState::Subscribed).await;
    let proof = desk.proof(ines.contact).await.expect("a proof");
    let there = call_in(&desk.birch);
    let asked = AskProofs {
        project: desk.project,
        audience: desk.news,
        contacts: vec![ines.contact],
    };
    let found = desk.consent.proofs(&there, asked).await;
    assert_eq!(found, Ok(Err(audience_not_found())));
    let held = desk.holds(&there, vec![proof]).await;
    assert_eq!(held, [Some(NoConsent::NotOnList)]);
    let transaction = bench.begin(desk.birch.id).await;
    let left = desk.consent.withdraw(&there, &transaction, leaves(&ines));
    assert_eq!(left.await, Ok(Err(membership_not_found())));
    bench.undo(transaction).await;
    let wanted = ListAudiences {
        project: desk.project,
    };
    let audiences = bench.audiences();
    assert_eq!(audiences.list(&there, wanted).await, Ok(Vec::new()));
    assert!(desk.proof(ines.contact).await.is_ok());
}
