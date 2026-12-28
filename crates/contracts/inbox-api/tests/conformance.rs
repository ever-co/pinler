// SPDX-License-Identifier: Apache-2.0
//! The fake passes the suite, and the suite notices each fault planted into it.
#![expect(
    clippy::expect_used,
    reason = "a test stops at the first thing that is not as it set it up"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use async_trait::async_trait;
use ever_pinler_connections_api::AccountId;
use ever_pinler_core::contract::{Answer, Call};
use ever_pinler_core::id::{ContactId, WorkspaceId};
use ever_pinler_core::principal::Workspace;
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_inbox_api::testing::FakeInbox;
use ever_pinler_inbox_api::testing::conformance::{self, Bench};
use ever_pinler_inbox_api::{
    AddMessage, AddedMessage, AnswerClass, Answers, AskAnswers, AskCoverage, AskMessages,
    AskReplyAddresses, AskReplyProof, Conversation, ConversationKind, ConversationState, Coverage,
    InboxThreads, LastWord, MAX_CONVERSATIONS, Measured, MessagePage, NoReply, NotMeasured,
    OpenConversation, ReadConversations, ReadSpan, ReplyProof, SenderId, SentMessageId, Sorted,
    StartFrom, Started, StillHold, TakeIn, TakenIn, ThreadMessage, ThreadMessageId,
    WhichConversations,
};
use ever_pinler_mail_api::Address;
use ever_pinler_mailbox_api::SenderProof;
use ever_pinler_projects_api::ProjectId;
use ever_pinler_test_utils::{
    CountedIds, FakeTransaction, TEST_NOW, Transactions, call_in, two_workspaces,
};

/// What a careless implementation could get wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    None,
    TakesAnyTitle,
    AddsAMailTwice,
    OneConversationForEachMail,
    AddsAgain,
    TakesOtherWordsForAKey,
    ForgetsWhoWaited,
    TakesEmptyWords,
    MixesWorkspaces,
    MixesTheOrder,
    TakesAnyNumber,
    ShowsTheNewestFirst,
    NeverEndsAPage,
    AnswersBeforeAnybodyWrote,
    ForgetsNeverAgain,
    ForgetsNeverAgainElsewhere,
    KeepsOldProofs,
    MixesTheProofs,
    StartsAgain,
    CallsAFormAMail,
    LetsAFormWait,
    TakesTheFurthestNumber,
    AsksWhoWroteFirst,
    ForgetsTheSignedAddress,
    BelievesAForgedSender,
    TakesAMailTwice,
    KeepsAnyMail,
    TakesACopyForAnother,
    MixesTheAccounts,
    ReadsEveryProject,
    ReadsAPausedAccount,
    BelievesEverySender,
    TakesAnybodyForThePerson,
    WritesWithTheErased,
    ForgetsTheMark,
    DropsAutomaticAnswers,
    CountsAPersonTwice,
    TakesAGuessForSure,
    CallsNothingZero,
    CallsUnreadZero,
    MixesTheSenders,
    ReadsEverySender,
    OneAddressForAll,
    SignsWhatNobodyReads,
    KeepsWhatIsUndone,
}

struct Inbox {
    inner: FakeInbox,
    fault: Fault,
    calls: Arc<AtomicU64>,
}

fn span() -> ReadSpan {
    ReadSpan {
        since: TEST_NOW,
        until: TEST_NOW,
    }
}

fn is_never_again(word: Option<&LastWord>) -> bool {
    let sorted = word.and_then(|word| word.sorted.as_ref());
    sorted.is_some_and(Sorted::ends_the_right_to_reply)
}

impl Inbox {
    fn has(&self, fault: Fault) -> bool {
        self.fault == fault
    }

    fn call(&self, call: &Call) -> Call {
        if self.has(Fault::MixesWorkspaces) {
            return call_in(&two_workspaces()[0]);
        }
        call.clone()
    }

    fn next(&self) -> u64 {
        self.calls.fetch_add(1, Ordering::SeqCst)
    }

    /// Another key for each call, where the fault is to forget them.
    fn key(&self, key: String, fault: Fault) -> String {
        if self.has(fault) {
            return format!("{key}:{}", self.next());
        }
        key
    }

    fn spoil(&self, mut conversation: Conversation) -> Conversation {
        match self.fault {
            Fault::ForgetsWhoWaited if conversation.waits_since.is_some() => {
                conversation.waits_since = Some(conversation.last_at);
            }
            Fault::CallsAFormAMail => conversation.kind = ConversationKind::Mail,
            Fault::LetsAFormWait if conversation.kind == ConversationKind::Form => {
                conversation.state = ConversationState::Theirs;
            }
            _ => {}
        }
        conversation
    }

    async fn conversation(&self, call: &Call, asked: AskReplyProof) -> Option<Conversation> {
        let asked = ReadConversations {
            project: asked.project,
            which: WhichConversations::These(vec![asked.conversation]),
        };
        let found = self.inner.read(call, asked).await.ok()?;
        found.into_iter().next()
    }

    /// The proof of somebody who did not look at the last word.
    async fn careless_proof(&self, call: &Call, asked: AskReplyProof) -> Option<ReplyProof> {
        let mut conversation = self.conversation(call, asked).await?;
        let word = conversation.last_word.get_or_insert(LastWord {
            message: ThreadMessageId(CountedIds::nth(1)),
            at: TEST_NOW,
            sorted: None,
        });
        word.sorted = None;
        ReplyProof::issue(&conversation, None).ok()
    }

    fn spoil_answers(&self, mut answers: Answers) -> Answers {
        let class = answers.classes.entry(AnswerClass::NotNow);
        match (self.fault, answers.measured) {
            (Fault::CountsAPersonTwice, _) => answers.people *= 2,
            (Fault::TakesAGuessForSure, _) => {
                *class.or_default() += answers.not_sorted;
                answers.not_sorted = 0;
            }
            (Fault::CallsNothingZero, Measured::Not(NotMeasured::NothingSent))
            | (Fault::CallsUnreadZero, Measured::Not(NotMeasured::NobodyReads)) => {
                answers.measured = Measured::Since { at: TEST_NOW };
            }
            _ => {}
        }
        answers
    }
}

#[async_trait]
impl InboxThreads for Inbox {
    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: OpenConversation,
    ) -> Answer<Result<Conversation, Problem>> {
        match self.fault {
            Fault::TakesAnyTitle => "Any title".clone_into(&mut asked.title),
            Fault::AddsAMailTwice => {
                asked.sent.id = SentMessageId(CountedIds::nth(0x3A1_0000 + self.next()));
            }
            Fault::OneConversationForEachMail => asked.record.id = asked.sent.id.uuid(),
            _ => {}
        }
        self.inner.open(call, transaction, asked).await
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: AddMessage,
    ) -> Answer<Result<ThreadMessage, Problem>> {
        asked.key = self.key(asked.key, Fault::AddsAgain);
        if let AddedMessage::Theirs { text, at, .. } = &mut asked.message {
            if self.has(Fault::TakesOtherWordsForAKey) {
                asked.key = format!("{}:{at}", asked.key);
            }
            if self.has(Fault::TakesEmptyWords) {
                text.push('.');
            }
        }
        self.inner.add(call, transaction, asked).await
    }

    async fn read(&self, call: &Call, mut asked: ReadConversations) -> Answer<Vec<Conversation>> {
        if let WhichConversations::These(ids) = &mut asked.which
            && self.has(Fault::TakesAnyNumber)
        {
            ids.truncate(MAX_CONVERSATIONS);
        }
        let mut found = self.inner.read(&self.call(call), asked).await?;
        if self.has(Fault::MixesTheOrder) {
            found.reverse();
        }
        Ok(found.into_iter().map(|one| self.spoil(one)).collect())
    }

    async fn messages(
        &self,
        call: &Call,
        asked: AskMessages,
    ) -> Answer<Result<MessagePage, Problem>> {
        let page = self.inner.messages(call, asked).await?;
        Ok(page.map(|mut page| {
            if self.has(Fault::NeverEndsAPage) {
                page.next = page.messages.last().map(|one| one.id);
            }
            if self.has(Fault::ShowsTheNewestFirst) {
                page.messages.reverse();
            }
            page
        }))
    }

    async fn reply_proof(
        &self,
        call: &Call,
        asked: AskReplyProof,
    ) -> Answer<Result<ReplyProof, Problem>> {
        let proof = self.inner.reply_proof(call, asked.clone()).await?;
        let Err(refused) = proof else {
            return Ok(proof);
        };
        let is_forgotten = match &*refused.code {
            "nothing_to_answer" => self.has(Fault::AnswersBeforeAnybodyWrote),
            "never_again" => self.has(Fault::ForgetsNeverAgain),
            _ => false,
        };
        if is_forgotten && let Some(proof) = self.careless_proof(call, asked).await {
            return Ok(Ok(proof));
        }
        Ok(Err(refused))
    }

    async fn still_holds(&self, call: &Call, held: StillHold) -> Answer<Vec<Option<NoReply>>> {
        let call = &self.call(call);
        let mut ended = self.inner.still_holds(call, held.clone()).await?;
        for (proof, reason) in held.proofs.iter().zip(&mut ended) {
            if *reason != Some(NoReply::NeverAgain) {
                continue;
            }
            let asked = AskReplyProof {
                project: proof.project(),
                conversation: proof.conversation(),
            };
            let conversation = self.conversation(call, asked).await;
            let word = conversation.and_then(|one| one.last_word);
            let is_elsewhere = !is_never_again(word.as_ref());
            let forgets_others = self.has(Fault::ForgetsNeverAgainElsewhere) && is_elsewhere;
            if self.has(Fault::KeepsOldProofs) || forgets_others {
                *reason = None;
            }
        }
        if self.has(Fault::MixesTheProofs) {
            ended.reverse();
        }
        Ok(ended)
    }

    async fn start_from(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        mut asked: StartFrom,
    ) -> Answer<Result<Started, Problem>> {
        asked.key = self.key(asked.key, Fault::StartsAgain);
        if self.has(Fault::TakesEmptyWords) {
            asked.text.push('.');
        }
        let started = self.inner.start_from(call, transaction, asked).await?;
        Ok(started.map(|mut started| {
            started.conversation = self.spoil(started.conversation);
            started
        }))
    }

    async fn reply_addresses(
        &self,
        call: &Call,
        asked: AskReplyAddresses,
    ) -> Answer<Vec<Option<Address>>> {
        let mut found = self.inner.reply_addresses(call, asked).await?;
        if self.has(Fault::OneAddressForAll) {
            let first = found[0].clone();
            found.fill(first);
        }
        if self.has(Fault::SignsWhatNobodyReads) {
            let signed = Address::parse("hello+r1@example.com").expect("an address");
            for address in &mut found {
                address.get_or_insert(signed.clone());
            }
        }
        Ok(found)
    }

    async fn answers(&self, call: &Call, asked: AskAnswers) -> Answer<Vec<Answers>> {
        let found = self.inner.answers(call, asked).await?;
        let found = found.into_iter().map(|one| self.spoil_answers(one));
        Ok(found.collect())
    }

    async fn coverage(&self, call: &Call, asked: AskCoverage) -> Answer<Vec<Coverage>> {
        let mut found = self.inner.coverage(call, asked).await?;
        if self.has(Fault::MixesTheSenders) {
            found.reverse();
        }
        if self.has(Fault::ReadsEverySender) {
            for one in &mut found {
                one.read.get_or_insert(span());
            }
        }
        Ok(found)
    }

    async fn take_in(&self, call: &Call, mut asked: TakeIn) -> Answer<TakenIn> {
        asked.key = self.key(asked.key, Fault::TakesAMailTwice);
        let head = &mut asked.mail.head;
        match self.fault {
            Fault::TakesACopyForAnother => head.number = None,
            Fault::MixesTheAccounts => asked.account = AccountId(CountedIds::nth(0xACC_0000)),
            Fault::BelievesEverySender => head.sender_proof = SenderProof::Proven,
            Fault::TakesAnybodyForThePerson => {
                head.from = Address::parse("ada@example.com").ok();
            }
            Fault::TakesTheFurthestNumber => head.answers.reverse(),
            Fault::AsksWhoWroteFirst => head.answers.clear(),
            Fault::ForgetsTheSignedAddress => head.recipients.clear(),
            Fault::BelievesAForgedSender => head.sender_proof = SenderProof::NotSaid,
            Fault::ForgetsTheMark => head.automatic = None,
            Fault::DropsAutomaticAnswers if head.automatic.is_some() => return Ok(TakenIn::Taken),
            _ => {}
        }
        let taken = self.inner.take_in(call, asked).await?;
        if self.has(Fault::KeepsAnyMail) {
            return Ok(TakenIn::Taken);
        }
        Ok(taken)
    }
}

struct FakeBench {
    inner: FakeInbox,
    fault: Fault,
    calls: Arc<AtomicU64>,
}

impl FakeBench {
    fn with(fault: Fault) -> Self {
        Self {
            inner: FakeInbox::default(),
            fault,
            calls: Arc::default(),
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
        if self.fault == Fault::KeepsWhatIsUndone {
            transaction.keep();
        } else {
            transaction.undo();
        }
    }
}

#[async_trait]
impl Bench for FakeBench {
    fn inbox(&self) -> Arc<dyn InboxThreads> {
        Arc::new(Inbox {
            inner: self.inner.clone(),
            fault: self.fault,
            calls: Arc::clone(&self.calls),
        })
    }

    async fn add_project(&self, _: &Workspace) -> ProjectId {
        let count = self.calls.fetch_add(1, Ordering::SeqCst);
        ProjectId(CountedIds::nth(0x9A0_0000 + count))
    }

    async fn add_person(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        address: &str,
    ) -> ContactId {
        self.inner.add_contact(workspace.id, project, address)
    }

    async fn add_sender(
        &self,
        workspace: &Workspace,
        project: ProjectId,
        read: Option<ReadSpan>,
    ) -> SenderId {
        let reads_all = self.fault == Fault::ReadsEveryProject;
        let read = read.or_else(|| reads_all.then(span));
        self.inner.add_sender(workspace.id, project, read)
    }

    async fn account(&self, _: &Workspace) -> AccountId {
        let count = self.calls.fetch_add(1, Ordering::SeqCst);
        AccountId(CountedIds::nth(0xACC_0000 + count))
    }

    async fn stop_reading(&self, workspace: &Workspace, account: AccountId) {
        if self.fault != Fault::ReadsAPausedAccount {
            self.inner.stop_reading(workspace.id, account);
        }
    }

    async fn erase_person(&self, workspace: &Workspace, contact: ContactId) {
        if self.fault != Fault::WritesWithTheErased {
            self.inner.erase_contact(workspace.id, contact);
        }
    }

    async fn sort(&self, workspace: &Workspace, message: ThreadMessageId, sorted: Sorted) {
        self.inner.sort(workspace.id, message, sorted);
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
    run!(
        one_conversation,
        adding,
        reading,
        the_right_to_answer,
        taking_it_back,
        starting_from_a_form,
        taking_in,
        serving,
        after_an_erase,
        automatic_answers,
        counting,
        coverage,
        undoing,
    )
}

#[tokio::test]
async fn the_fake_passes_the_suite() {
    assert_eq!(failed(Fault::None).await, [] as [&str; 0]);
}

#[tokio::test]
async fn the_suite_notices_every_planted_fault() {
    let table = [
        (Fault::TakesAnyTitle, "one_conversation"),
        (Fault::AddsAMailTwice, "one_conversation"),
        (Fault::OneConversationForEachMail, "one_conversation"),
        (Fault::AddsAgain, "adding"),
        (Fault::AddsAgain, "undoing"),
        (Fault::TakesOtherWordsForAKey, "adding"),
        (Fault::ForgetsWhoWaited, "adding"),
        (Fault::TakesEmptyWords, "adding"),
        (Fault::TakesEmptyWords, "starting_from_a_form"),
        (Fault::MixesWorkspaces, "reading"),
        (Fault::MixesWorkspaces, "the_right_to_answer"),
        (Fault::MixesTheOrder, "reading"),
        (Fault::TakesAnyNumber, "reading"),
        (Fault::ShowsTheNewestFirst, "reading"),
        (Fault::NeverEndsAPage, "reading"),
        (Fault::AnswersBeforeAnybodyWrote, "the_right_to_answer"),
        (Fault::ForgetsNeverAgain, "the_right_to_answer"),
        (Fault::ForgetsNeverAgainElsewhere, "the_right_to_answer"),
        (Fault::KeepsOldProofs, "the_right_to_answer"),
        (Fault::MixesTheProofs, "the_right_to_answer"),
        (Fault::StartsAgain, "starting_from_a_form"),
        (Fault::CallsAFormAMail, "starting_from_a_form"),
        (Fault::LetsAFormWait, "starting_from_a_form"),
        (Fault::TakesTheFurthestNumber, "taking_in"),
        (Fault::AsksWhoWroteFirst, "taking_in"),
        (Fault::ForgetsTheSignedAddress, "taking_in"),
        (Fault::BelievesAForgedSender, "taking_in"),
        (Fault::TakesAMailTwice, "taking_in"),
        (Fault::KeepsAnyMail, "taking_in"),
        (Fault::TakesACopyForAnother, "taking_in"),
        (Fault::MixesTheAccounts, "taking_in"),
        (Fault::ReadsEveryProject, "serving"),
        (Fault::ReadsAPausedAccount, "serving"),
        (Fault::ForgetsNeverAgain, "taking_it_back"),
        (Fault::BelievesEverySender, "taking_it_back"),
        (Fault::TakesAnybodyForThePerson, "taking_it_back"),
        (Fault::WritesWithTheErased, "after_an_erase"),
        (Fault::ForgetsTheMark, "automatic_answers"),
        (Fault::DropsAutomaticAnswers, "automatic_answers"),
        (Fault::CountsAPersonTwice, "counting"),
        (Fault::TakesAGuessForSure, "counting"),
        (Fault::CallsNothingZero, "counting"),
        (Fault::CallsUnreadZero, "counting"),
        (Fault::MixesTheSenders, "coverage"),
        (Fault::ReadsEverySender, "coverage"),
        (Fault::OneAddressForAll, "coverage"),
        (Fault::SignsWhatNobodyReads, "coverage"),
        (Fault::KeepsWhatIsUndone, "undoing"),
    ];
    for (fault, case) in table {
        let failed = failed(fault).await;
        assert!(
            failed.contains(&case),
            "{fault:?} fails {failed:?}, not {case}"
        );
    }
}
