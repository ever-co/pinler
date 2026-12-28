// SPDX-License-Identifier: Apache-2.0
//! What other modules ask the inbox. Each answer is about the workspace of the call.

use std::collections::HashMap;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_inbox_api::{
    AddMessage, Answers, AskAnswers, AskCoverage, AskMessages, AskReplyAddresses, AskReplyProof,
    Conversation, ConversationId, Coverage, InboxThreads, MessagePage, NoReply, OpenConversation,
    ReadConversations, ReplyProof, StartFrom, Started, StillHold, TakeIn, TakenIn, ThreadMessage,
    WhichConversations, conversation_not_found,
};
use ever_pinler_mail_api::Address;
use ever_pinler_module_api::ModuleContext;
use ever_pinler_projects_api::ProjectId;

use crate::halt::Halt;
use crate::persons::Persons;
use crate::store::{conversations, covered, messages};
use crate::tables::conversation;
use crate::ways::{handed, take_in};
use crate::{addresses, figures, reply};

/// The transaction of a caller, which has to be for the workspace of the call.
pub(crate) fn of_caller<'a>(
    call: &Call,
    transaction: &'a dyn Transaction,
) -> Answer<&'a TenantTxn> {
    let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
    if txn.scope() != &call.scope()? {
        let log = "the transaction is for another workspace than the call";
        return Err(CallError::permanent("other_workspace", log));
    }
    Ok(txn)
}

/// `inbox.threads@1`.
pub(crate) struct ThreadsService(pub(crate) ModuleContext);

impl ThreadsService {
    const fn persons<'a>(&'a self, call: &'a Call, txn: &'a TenantTxn) -> Persons<'a> {
        let cx = &self.0;
        Persons { cx, call, txn }
    }

    /// Reads in a transaction of its own.
    async fn read_in<T>(
        &self,
        call: &Call,
        read: impl AsyncFnOnce(&TenantTxn) -> Result<T, DbErr> + Send,
    ) -> Answer<T> {
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let found = read(&txn).await.map_err(unanswered)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(found)
    }
}

async fn one_of(
    txn: &TenantTxn,
    project: ProjectId,
    id: ConversationId,
) -> Result<Option<conversation::Model>, DbErr> {
    let mut found = conversations::by_ids(txn, Some(project), [id.uuid()]).await?;
    Ok(found.pop())
}

async fn open(persons: Persons<'_>, asked: OpenConversation) -> Result<Conversation, Halt> {
    asked.check()?;
    let row = handed::open(persons, asked).await?;
    Ok(conversations::whole_one(persons.txn, row).await?)
}

async fn read(txn: &TenantTxn, asked: ReadConversations) -> Result<Vec<Conversation>, DbErr> {
    let project = asked.project;
    match asked.which {
        WhichConversations::These(ids) => {
            let wanted = ids.iter().map(|id| id.uuid());
            let rows = conversations::by_ids(txn, Some(project), wanted).await?;
            let found = conversations::whole(txn, rows).await?;
            let found: HashMap<_, _> = found.into_iter().map(|one| (one.id, one)).collect();
            let in_order = ids.iter().filter_map(|id| found.get(id).cloned());
            Ok(in_order.collect())
        }
        WhichConversations::About(record) => {
            let rows = conversations::about_record(txn, project, &record).await?;
            conversations::whole(txn, rows).await
        }
    }
}

async fn page(txn: &TenantTxn, asked: AskMessages) -> Result<Result<MessagePage, Problem>, DbErr> {
    let is_there = one_of(txn, asked.project, asked.conversation).await?;
    if is_there.is_none() {
        return Ok(Err(conversation_not_found()));
    }
    messages::page(txn, &asked).await.map(Ok)
}

async fn proof(persons: Persons<'_>, asked: AskReplyProof) -> Result<ReplyProof, Halt> {
    let row = one_of(persons.txn, asked.project, asked.conversation).await?;
    let row = row.ok_or_else(|| NoReply::NoConversation.problem())?;
    let conversation = conversations::whole_one(persons.txn, row).await?;
    let proof = reply::proof(persons, &conversation).await?;
    Ok(proof.map_err(NoReply::problem)?)
}

#[async_trait]
impl InboxThreads for ThreadsService {
    async fn open(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: OpenConversation,
    ) -> Answer<Result<Conversation, Problem>> {
        let txn = of_caller(call, transaction)?;
        Halt::answer(open(self.persons(call, txn), asked).await)
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AddMessage,
    ) -> Answer<Result<ThreadMessage, Problem>> {
        let txn = of_caller(call, transaction)?;
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        Halt::answer(handed::add(&self.0, txn, asked).await)
    }

    async fn read(&self, call: &Call, asked: ReadConversations) -> Answer<Vec<Conversation>> {
        asked.check()?;
        self.read_in(call, async |txn| read(txn, asked).await).await
    }

    async fn messages(
        &self,
        call: &Call,
        asked: AskMessages,
    ) -> Answer<Result<MessagePage, Problem>> {
        asked.check()?;
        self.read_in(call, async |txn| page(txn, asked).await).await
    }

    async fn reply_proof(
        &self,
        call: &Call,
        asked: AskReplyProof,
    ) -> Answer<Result<ReplyProof, Problem>> {
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let proof = proof(self.persons(call, &txn), asked).await;
        let proof = Halt::answer(proof)?;
        txn.commit().await.map_err(unanswered)?;
        Ok(proof)
    }

    async fn still_holds(&self, call: &Call, held: StillHold) -> Answer<Vec<Option<NoReply>>> {
        held.check()?;
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let ended = reply::ended(self.persons(call, &txn), &held.proofs).await?;
        txn.commit().await.map_err(unanswered)?;
        Ok(ended)
    }

    async fn start_from(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: StartFrom,
    ) -> Answer<Result<Started, Problem>> {
        let txn = of_caller(call, transaction)?;
        if let Err(refused) = asked.check()? {
            return Ok(Err(refused));
        }
        Halt::answer(handed::start(self.persons(call, txn), asked).await)
    }

    async fn reply_addresses(
        &self,
        call: &Call,
        asked: AskReplyAddresses,
    ) -> Answer<Vec<Option<Address>>> {
        asked.check()?;
        addresses::reply_addresses(&self.0, call, asked).await
    }

    async fn answers(&self, call: &Call, asked: AskAnswers) -> Answer<Vec<Answers>> {
        asked.check()?;
        let now = self.0.now();
        let count = async |txn: &TenantTxn| {
            let mut counted = Vec::with_capacity(asked.about.len());
            for about in asked.about {
                counted.push(figures::answers(txn, asked.project, about, now).await?);
            }
            Ok(counted)
        };
        self.read_in(call, count).await
    }

    async fn coverage(&self, call: &Call, asked: AskCoverage) -> Answer<Vec<Coverage>> {
        asked.check()?;
        let now = self.0.now();
        let (project, senders) = (asked.project, asked.senders);
        let spans = self.read_in(call, async |txn| {
            covered::read_spans(txn, project, &senders, now).await
        });
        let spans = spans.await?;
        let of_one = |sender| Coverage {
            sender,
            read: spans.get(&sender).copied(),
        };
        Ok(senders.iter().copied().map(of_one).collect())
    }

    async fn take_in(&self, call: &Call, asked: TakeIn) -> Answer<TakenIn> {
        asked.check()?;
        take_in::take_in(&self.0, call, asked).await
    }
}

#[cfg(test)]
mod tests;
