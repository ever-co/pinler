// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::language::Language;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::testing::FakeSubscribers;
use ever_pinler_subscribers_api::testing::conformance::{self, Bench};
use ever_pinler_subscribers_api::{
    AskProofs, AskRecipients, Audience, AudienceId, ConsentProof, ListAudiences, MAX_PEOPLE,
    MayGet, Membership, MembershipState, NoConsent, ProofFor, RecipientPage, StillHold,
    SubscriberAudiences, SubscriberConsent, Withdraw,
};
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces,
};
use time::Duration;

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    ForgetsTheLanguage,
    MixesTheOrder,
    LeavesPeopleOut,
    TakesAnyNumber,
    BelievesEveryProof,
    SaysLeftForEverything,
    TakesAnOlderWord,
    KeepsWhatIsUndone,
    NotesASecondWord,
    CountsWhoLeft,
    RepeatsAcrossPages,
    NeverEnds,
    MixesWorkspaces,
}

struct Subscribers {
    inner: FakeSubscribers,
    fault: Fault,
}

impl Subscribers {
    fn call(&self, call: &Call) -> Call {
        if self.fault == Fault::MixesWorkspaces {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }
}

/// The same proof as if nobody had chosen a language.
fn without_language(proof: &ConsentProof) -> ConsentProof {
    let member = Membership {
        id: proof.membership(),
        audience: proof.audience(),
        contact: proof.contact(),
        state: MembershipState::Subscribed,
        language: None,
        since: proof.since(),
    };
    ConsentProof::issue(proof.project(), &member).expect("a proof")
}

#[async_trait]
impl SubscriberConsent for Subscribers {
    async fn proofs(
        &self,
        call: &Call,
        mut asked: AskProofs,
    ) -> Answer<Result<Vec<ProofFor>, Problem>> {
        match self.fault {
            Fault::TakesAnyNumber => asked.contacts.truncate(MAX_PEOPLE),
            Fault::MixesTheOrder => asked.contacts.reverse(),
            _ => {}
        }
        let found = self.inner.proofs(&self.call(call), asked).await?;
        Ok(found.map(|mut found| {
            if self.fault == Fault::LeavesPeopleOut {
                found.retain(|one| one.answer != MayGet::No(NoConsent::NotOnList));
            }
            for one in &mut found {
                if let (Fault::ForgetsTheLanguage, MayGet::Yes(proof)) = (self.fault, &one.answer) {
                    one.answer = MayGet::Yes(without_language(proof));
                }
            }
            found
        }))
    }

    async fn still_holds(&self, call: &Call, held: StillHold) -> Answer<Vec<Option<NoConsent>>> {
        let mut answers = self.inner.still_holds(&self.call(call), held).await?;
        for answer in &mut answers {
            match self.fault {
                Fault::BelievesEveryProof => *answer = None,
                Fault::SaysLeftForEverything => *answer = answer.map(|_| NoConsent::Left),
                _ => {}
            }
        }
        Ok(answers)
    }

    async fn withdraw(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut withdraw: Withdraw,
    ) -> Answer<Result<Membership, Problem>> {
        let call = &self.call(call);
        let at = withdraw.at;
        match self.fault {
            Fault::TakesAnOlderWord => withdraw.at = at.max(TEST_NOW + Duration::HOUR),
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.inner.withdraw(call, &own, withdraw).await;
                own.keep();
                return answer;
            }
            _ => {}
        }
        let left = self.inner.withdraw(call, transaction, withdraw).await?;
        Ok(left.map(|mut left| {
            if self.fault == Fault::NotesASecondWord {
                left.since = at;
            }
            left
        }))
    }
}

#[async_trait]
impl SubscriberAudiences for Subscribers {
    async fn list(&self, call: &Call, wanted: ListAudiences) -> Answer<Vec<Audience>> {
        let mut found = self.inner.list(&self.call(call), wanted).await?;
        if self.fault == Fault::CountsWhoLeft {
            for one in &mut found {
                one.subscribed *= 2;
            }
        }
        Ok(found)
    }

    async fn recipients(
        &self,
        call: &Call,
        mut asked: AskRecipients,
    ) -> Answer<Result<RecipientPage, Problem>> {
        if self.fault == Fault::RepeatsAcrossPages {
            asked.after = None;
        }
        let page = self.inner.recipients(&self.call(call), asked).await?;
        Ok(page.map(|mut page| {
            if self.fault == Fault::NeverEnds {
                page.next = page.proofs.last().map(ConsentProof::membership);
            }
            page
        }))
    }
}

struct FakeBench {
    inner: FakeSubscribers,
    fault: Fault,
    projects: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeSubscribers::default(),
            fault,
            projects: AtomicU64::new(0),
        }
    }

    fn subscribers(&self) -> Subscribers {
        Subscribers {
            inner: self.inner.clone(),
            fault: self.fault,
        }
    }
}

#[async_trait]
impl Transactions for FakeBench {
    type Transaction = FakeTransaction;

    async fn begin(&self, _: WorkspaceId) -> FakeTransaction {
        FakeTransaction::begin()
    }

    async fn keep(&self, transaction: FakeTransaction) {
        transaction.keep();
    }

    async fn undo(&self, transaction: FakeTransaction) {
        transaction.undo();
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn consent(&self) -> Arc<dyn SubscriberConsent> {
        Arc::new(self.subscribers())
    }

    fn audiences(&self) -> Arc<dyn SubscriberAudiences> {
        Arc::new(self.subscribers())
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.projects.fetch_add(1, Ordering::SeqCst);
        ProjectId(CountedIds::nth(0x9A0_0000 + count))
    }

    async fn add_audience(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        name: &str,
    ) -> AudienceId {
        self.inner.add_audience(workspace.id, project, name)
    }

    async fn close(&self, _: &Workspace, audience: AudienceId) {
        self.inner.close(audience);
    }

    async fn put(
        &self,
        _: &Workspace,
        audience: AudienceId,
        person: u64,
        state: MembershipState,
        language: Option<Language>,
    ) -> Membership {
        let contact = ContactId(CountedIds::nth(0xC0_0000 + person));
        let id = self.inner.put(audience, contact, state, language.clone());
        Membership {
            id,
            audience,
            contact,
            state,
            language,
            since: TEST_NOW,
        }
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(proving, holding, leaving, listing, keeping_apart)
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::ForgetsTheLanguage, "proving"),
        (Fault::MixesTheOrder, "proving"),
        (Fault::LeavesPeopleOut, "proving"),
        (Fault::TakesAnyNumber, "proving"),
        (Fault::BelievesEveryProof, "holding"),
        (Fault::SaysLeftForEverything, "holding"),
        (Fault::TakesAnOlderWord, "leaving"),
        (Fault::KeepsWhatIsUndone, "leaving"),
        (Fault::NotesASecondWord, "leaving"),
        (Fault::CountsWhoLeft, "listing"),
        (Fault::RepeatsAcrossPages, "listing"),
        (Fault::NeverEnds, "listing"),
        (Fault::MixesWorkspaces, "keeping_apart"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}

#[tokio::test]
async fn the_fake_keeps_each_word_to_leave_once() {
    let bench = FakeBench::with(Fault::None);
    conformance::leaving(&bench).await;
    let words = bench.inner.withdrawn();
    assert_eq!(words.len(), 2, "one of each who left");
    assert_eq!(words[0].reason.as_deref(), Some("Too many mails"));
}
