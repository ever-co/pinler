// SPDX-License-Identifier: Apache-2.0
//! Two people turn out to be one. Their memberships stay on the ids they were made with, and one answer holds for both.

use ever_pinler_subscribers_api::{
    AskProofs, AskRecipients, ConsentProof, MayGet, NoConsent, StillHold, Withdraw, WithdrawnHow,
};
use time::Duration;

use super::*;

struct Desk {
    bench: ModuleBench,
    acme: Workspace,
    project: ProjectId,
    news: AudienceId,
    /// Under the address they have now.
    now: Membership,
    /// Under the one they had.
    before: Membership,
}

impl Desk {
    /// Somebody with a membership under each of two addresses, before anybody knows that they are one person.
    async fn new() -> Self {
        let bench = ModuleBench::watched().await;
        let [acme, _] = two_workspaces();
        let project = Bench::add_project(&bench, &acme).await;
        let news = Bench::add_audience(&bench, &acme, project, "Product news").await;
        let state = MembershipState::Subscribed;
        let now = bench.put(&acme, news, 1, state, None).await;
        let before = bench.put(&acme, news, 2, state, None).await;
        Self {
            bench,
            acme,
            project,
            news,
            now,
            before,
        }
    }

    async fn become_one(&self) {
        let txn = self.bench.txn(&self.acme).await;
        let merge = MergeContacts {
            project: self.project,
            stays: self.now.contact,
            goes: self.before.contact,
            actor: Actor::LocalOwner,
        };
        let people = &self.bench.people;
        let one = people.merge(&call_in(&self.acme), &txn, merge).await;
        one.expect("an answer").expect("one person");
        txn.commit().await.expect("kept");
    }

    async fn leaves(&self, member: &Membership, at: time::OffsetDateTime) -> Membership {
        let txn = self.bench.txn(&self.acme).await;
        let word = Withdraw {
            membership: member.id,
            at,
            how: WithdrawnHow::Link,
            visit: None,
            reason: None,
            actor: Actor::LocalOwner,
        };
        let call = call_in(&self.acme);
        let left = self.bench.consent().withdraw(&call, &txn, word).await;
        txn.commit().await.expect("kept");
        left.expect("an answer").expect("their membership")
    }

    async fn answers(&self) -> Vec<MayGet> {
        let asked = AskProofs {
            project: self.project,
            audience: self.news,
            contacts: vec![self.now.contact, self.before.contact],
        };
        let call = call_in(&self.acme);
        let found = self.bench.consent().proofs(&call, asked).await;
        let found = found.expect("an answer").expect("the audience");
        found.into_iter().map(|one| one.answer).collect()
    }

    async fn recipients(&self) -> Vec<ContactId> {
        let asked = AskRecipients {
            project: self.project,
            audience: self.news,
            after: None,
            limit: 10,
        };
        let call = call_in(&self.acme);
        let page = self.bench.audiences().recipients(&call, asked).await;
        let page = page.expect("an answer").expect("the audience");
        assert_eq!(page.next, None);
        page.proofs.iter().map(ConsentProof::contact).collect()
    }
}

#[tokio::test]
async fn one_person_gets_one_mail() {
    let desk = Desk::new().await;
    let two = vec![desk.now.contact, desk.before.contact];
    assert_eq!(desk.recipients().await, two);
    desk.become_one().await;
    assert_eq!(desk.recipients().await, [desk.now.contact]);
    let answers = desk.answers().await;
    let named: Vec<ContactId> = answers
        .iter()
        .map(|answer| match answer {
            MayGet::Yes(proof) => proof.contact(),
            MayGet::No(why) => panic!("no proof: {why:?}"),
        })
        .collect();
    assert_eq!(named, two, "each under the id that was asked with");
}

#[tokio::test]
async fn a_no_holds_for_every_address_they_have() {
    let desk = Desk::new().await;
    desk.become_one().await;
    let answers = desk.answers().await;
    let proofs = answers.into_iter().filter_map(|answer| match answer {
        MayGet::Yes(proof) => Some(proof),
        MayGet::No(_) => None,
    });
    let proofs: Vec<_> = proofs.collect();
    assert_eq!(proofs.len(), 2);
    let left = desk.leaves(&desk.before, TEST_NOW + Duration::HOUR).await;
    assert_eq!(left.id, desk.before.id, "the one that was asked for");
    let members = desk.bench.members(&desk.acme, desk.news).await;
    let is_out = |row: &membership::Model| row.state == StoredState::Unsubscribed;
    assert!(members.iter().all(is_out), "{members:?}");
    let no = || MayGet::No(NoConsent::Left);
    assert_eq!(desk.answers().await, [no(), no()]);
    let call = call_in(&desk.acme);
    let consent = desk.bench.consent();
    let held = consent.still_holds(&call, StillHold { proofs }).await;
    let gone = Some(NoConsent::Left);
    assert_eq!(held, Ok(vec![gone, gone]));
    assert_eq!(desk.recipients().await, []);
}

#[tokio::test]
async fn a_no_from_before_they_were_one_holds_for_both() {
    let desk = Desk::new().await;
    desk.leaves(&desk.before, TEST_NOW + Duration::HOUR).await;
    assert_eq!(desk.recipients().await, [desk.now.contact]);
    desk.become_one().await;
    assert_eq!(desk.recipients().await, []);
    let no = || MayGet::No(NoConsent::Left);
    assert_eq!(desk.answers().await, [no(), no()]);
}
