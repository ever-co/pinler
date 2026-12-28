// SPDX-License-Identifier: Apache-2.0
//! The fake takes sign-ups as the suite says, and the suite notices each fault planted into it.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::WorkspaceId;
use ever_pinler_core::language::Language;
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_mail_api::Address;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_subscribers_api::testing::FakeSubscribers;
use ever_pinler_subscribers_api::testing::signup_conformance::{self, SignupBench};
use ever_pinler_subscribers_api::{
    Agreed, AskConsentTexts, AudienceId, ConsentText, ConsentTextId, Join, SignupEvidence,
    SubscriberSignup, audience_closed, unknown_consent_text,
};
use ever_pinler_test_utils::{CountedIds, FakeTransaction, Transactions, call_in, two_workspaces};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    ShowsOldTexts,
    MixesTheLanguages,
    TakesASecondTime,
    TakesAnyKey,
    KeepsWhatIsUndone,
    ForgetsTheCountry,
    TellsWhoIsThere,
    TellsWhoWantsNoMail,
    TakesAnyText,
    WantsTheNewestText,
    TakesPeopleIntoAClosedOne,
    MixesWorkspaces,
}

struct Subscribers {
    inner: FakeSubscribers,
    fault: Fault,
    never: Arc<std::sync::Mutex<Vec<Address>>>,
}

impl Subscribers {
    fn call(&self, call: &Call) -> Call {
        if self.fault == Fault::MixesWorkspaces {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    /// Whether this fault changes what comes of a sign-up before it is taken.
    async fn refusal(&self, call: &Call, join: &Join) -> Option<Problem> {
        match self.fault {
            Fault::TellsWhoIsThere => {
                let joined = self.inner.joined();
                let is_there = |one: &Join| one.address == join.address && one.key != join.key;
                joined.iter().any(is_there).then(audience_closed)
            }
            Fault::TellsWhoWantsNoMail => {
                let never = self.never.lock().map(|never| never.contains(&join.address));
                never.unwrap_or_default().then(audience_closed)
            }
            Fault::WantsTheNewestText => {
                let asked = AskConsentTexts {
                    project: join.project,
                    audience: join.audience,
                };
                let texts = self.inner.texts(call, asked).await.ok()?.ok()?;
                let agreed = join.evidence.agreed.text()?;
                let is_newest = texts.iter().any(|one| one.id == agreed);
                (!is_newest).then(unknown_consent_text)
            }
            _ => None,
        }
    }
}

#[async_trait]
impl SubscriberSignup for Subscribers {
    async fn texts(
        &self,
        call: &Call,
        asked: AskConsentTexts,
    ) -> Answer<Result<Vec<ConsentText>, Problem>> {
        let found = self.inner.texts(&self.call(call), asked).await?;
        Ok(found.map(|mut found| {
            match self.fault {
                Fault::ShowsOldTexts => {
                    for one in &mut found {
                        one.text = String::from("An older text");
                    }
                }
                Fault::MixesTheLanguages => found.reverse(),
                _ => {}
            }
            found
        }))
    }

    async fn join(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut join: Join,
    ) -> Answer<Result<(), Problem>> {
        let call = &self.call(call);
        if let Some(refusal) = self.refusal(call, &join).await {
            return Ok(Err(refusal));
        }
        match self.fault {
            Fault::TakesASecondTime => {
                join.key = format!("{}#{}", join.key, self.inner.joined().len());
            }
            Fault::TakesAnyKey if join.key.is_empty() || join.key.len() > 100 => {
                return Ok(Ok(()));
            }
            Fault::ForgetsTheCountry => join.evidence.country = None,
            Fault::TakesAnyText => join.evidence.agreed = Agreed::Button { text: None },
            Fault::KeepsWhatIsUndone => {
                let own = FakeTransaction::begin();
                let answer = self.inner.join(call, &own, join).await;
                own.keep();
                return answer;
            }
            _ => {}
        }
        let taken = self.inner.join(call, transaction, join).await?;
        if self.fault == Fault::TakesPeopleIntoAClosedOne && taken == Err(audience_closed()) {
            return Ok(Ok(()));
        }
        Ok(taken)
    }
}

struct FakeBench {
    inner: FakeSubscribers,
    fault: Fault,
    never: Arc<std::sync::Mutex<Vec<Address>>>,
    projects: AtomicU64,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeSubscribers::default(),
            fault,
            never: Arc::default(),
            projects: AtomicU64::new(0),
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
impl SignupBench for FakeBench {
    fn signup(&self) -> Arc<dyn SubscriberSignup> {
        Arc::new(Subscribers {
            inner: self.inner.clone(),
            fault: self.fault,
            never: Arc::clone(&self.never),
        })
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

    async fn approve_text(
        &self,
        _: &Workspace,
        audience: AudienceId,
        language: Language,
        text: &str,
    ) -> ConsentTextId {
        self.inner.approve_text(audience, language, text)
    }

    async fn never_write(&self, _: &Workspace, address: &Address) {
        if let Ok(mut never) = self.never.lock() {
            never.push(address.clone());
        }
    }

    async fn taken(&self, _: &Workspace, audience: AudienceId) -> Vec<(Address, SignupEvidence)> {
        let joined = self.inner.joined().into_iter();
        let own = joined.filter(|one| one.audience == audience);
        own.map(|one| (one.address, one.evidence)).collect()
    }
}

/// Runs every case with this fault, and answers the names of those that failed.
async fn failed(fault: Fault) -> Vec<&'static str> {
    macro_rules! run {
        ($($case:ident),+ $(,)?) => {{
            let mut failed = Vec::new();
            $(
                let bench = FakeBench::with(fault);
                let case = tokio::spawn(async move { signup_conformance::$case(&bench).await });
                if case.await.is_err() {
                    failed.push(stringify!($case));
                }
            )+
            failed
        }};
    }
    run!(
        reading_texts,
        joining,
        telling_nothing,
        refusing,
        keeping_apart
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::ShowsOldTexts, "reading_texts"),
        (Fault::MixesTheLanguages, "reading_texts"),
        (Fault::TakesASecondTime, "joining"),
        (Fault::TakesAnyKey, "joining"),
        (Fault::KeepsWhatIsUndone, "joining"),
        (Fault::ForgetsTheCountry, "joining"),
        (Fault::TellsWhoIsThere, "telling_nothing"),
        (Fault::TellsWhoWantsNoMail, "telling_nothing"),
        (Fault::TakesAnyText, "refusing"),
        (Fault::WantsTheNewestText, "refusing"),
        (Fault::TakesPeopleIntoAClosedOne, "refusing"),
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
