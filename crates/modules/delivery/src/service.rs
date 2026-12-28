// SPDX-License-Identifier: Apache-2.0
//! What other modules ask this one.

use std::sync::Arc;

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{TenantTxn, unanswered};
use ever_pinler_delivery_api::{
    AddEntry, AddedEntry, AskBlocks, AskBlocksHere, AskClients, Clients, DeliverySuppression,
    ImportEntries, ImportedEntries, Level, LiftEntry, LiftedEntry, ReadFor, SignedUpAgain,
    Standing,
};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{AskKnownBy, Contacts, KnownBy, WhoIs};
use ever_pinler_projects_api::{ProjectId, Projects};
use ever_pinler_subscribers_api::at_most_500;

use crate::blocks::{About, DoNotWrite, Halt, Place, Somebody};

/// `delivery.suppression@1`.
pub(crate) struct SuppressionService(pub(crate) ModuleContext);

/// The transaction of a caller, which has to be for the workspace of the call.
fn txn_of<'a>(call: &Call, transaction: &'a dyn Transaction) -> Answer<&'a TenantTxn> {
    let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
    if txn.scope() != &call.scope()? {
        let log = "the transaction is for another workspace than the call";
        return Err(CallError::permanent("other_workspace", log));
    }
    Ok(txn)
}

impl SuppressionService {
    /// Everything the project knows each of them by, in their order.
    pub(crate) async fn look_up(
        &self,
        call: &Call,
        transaction: Option<&dyn Transaction>,
        project: ProjectId,
        people: Vec<Option<WhoIs>>,
    ) -> Answer<Vec<Somebody>> {
        let who: Vec<WhoIs> = people.iter().flatten().cloned().collect();
        let mut known = Vec::new();
        if !who.is_empty() {
            let contacts: Arc<dyn Contacts> =
                self.0.service(&call.scope()?).await.map_err(unanswered)?;
            let asked = AskKnownBy { project, who };
            known = match transaction {
                Some(transaction) => contacts.known_by_here(call, transaction, asked).await?,
                None => contacts.known_by(call, asked).await?,
            };
        }
        let mut known = known.into_iter();
        let mut found = Vec::with_capacity(people.len());
        for who in people {
            let theirs = match &who {
                Some(_) => known.next().ok_or_else(too_few)?,
                None => KnownBy::default(),
            };
            found.push(Somebody { who, known: theirs });
        }
        Ok(found)
    }

    /// Whom each of these is about, or the refusal for an id nobody here has and for a company nobody can mean.
    pub(crate) async fn about(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        project: ProjectId,
        read: Vec<(ReadFor, Level)>,
    ) -> Answer<Result<Vec<About>, Problem>> {
        if let Err(refused) = self.refuse_wrong_companies(call, project, &read).await? {
            return Ok(Err(refused));
        }
        let who = read.iter().map(|(read, _)| About::who(read)).collect();
        let found = self.look_up(call, Some(transaction), project, who).await?;
        let about = read.into_iter().zip(found);
        Halt::answer(
            about
                .map(|((read, _), somebody)| About::of(read, somebody))
                .collect(),
        )
    }

    pub(crate) fn list<'a>(&'a self, txn: &'a TenantTxn) -> DoNotWrite<'a> {
        DoNotWrite { cx: &self.0, txn }
    }
}

fn too_few() -> CallError {
    CallError::permanent(
        "too_few_answers",
        "people left out somebody it was asked about",
    )
}

#[async_trait]
impl DeliverySuppression for SuppressionService {
    async fn ask(&self, call: &Call, asked: AskBlocks) -> Answer<Vec<Standing>> {
        at_most_500(asked.people.len())?;
        let who = asked.people.iter().map(Somebody::who).collect();
        let known = self.look_up(call, None, asked.project, who).await?;
        let txn = self.0.txn(&call.scope()?).await.map_err(unanswered)?;
        let place = Place {
            project: asked.project,
            audiences: asked.audience.into(),
        };
        let people = asked.people.into_iter().zip(known).collect();
        never_refused(self.list(&txn).standings(place, people).await)
    }

    async fn ask_here(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskBlocksHere,
    ) -> Answer<Standing> {
        let txn = txn_of(call, transaction)?;
        let who = vec![Somebody::who(&asked.who)];
        let known = self
            .look_up(call, Some(transaction), asked.project, who)
            .await?;
        let place = Place {
            project: asked.project,
            audiences: asked.audience.into(),
        };
        let people = std::iter::once(asked.who).zip(known).collect();
        let found = never_refused(self.list(txn).standings(place, people).await)?;
        found.into_iter().next().ok_or_else(too_few)
    }

    async fn add(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AddEntry,
    ) -> Answer<Result<AddedEntry, Problem>> {
        let read = match asked.check()? {
            Ok(read) => read,
            Err(refused) => return Ok(Err(refused)),
        };
        let txn = txn_of(call, transaction)?;
        let read = vec![(read, asked.level)];
        let about = self.about(call, transaction, asked.project, read);
        let about = match about.await? {
            Ok(about) => about.into_iter().next().ok_or_else(too_few)?,
            Err(refused) => return Ok(Err(refused)),
        };
        Halt::answer(self.list(txn).add(about, asked).await)
    }

    async fn import(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: ImportEntries,
    ) -> Answer<Result<ImportedEntries, Problem>> {
        let read = match asked.check()? {
            Ok(read) => read,
            Err(refused) => return Ok(Err(refused)),
        };
        let txn = txn_of(call, transaction)?;
        let levels = asked.entries.iter().map(|line| line.level);
        let read = read.into_iter().zip(levels).collect();
        let about = self.about(call, transaction, asked.project, read);
        match about.await? {
            Ok(about) => Halt::answer(self.list(txn).import(about, &asked).await),
            Err(refused) => Ok(Err(refused)),
        }
    }

    async fn lift(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: LiftEntry,
    ) -> Answer<Result<Option<LiftedEntry>, Problem>> {
        let txn = txn_of(call, transaction)?;
        Halt::answer(self.list(txn).lift(asked).await)
    }

    async fn signed_up_again(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        word: SignedUpAgain,
    ) -> Answer<Result<Vec<LiftedEntry>, Problem>> {
        let txn = txn_of(call, transaction)?;
        let who = vec![Some(WhoIs::Contact(word.contact))];
        let known = self
            .look_up(call, Some(transaction), word.project, who)
            .await?;
        let somebody = known.into_iter().next().ok_or_else(too_few)?;
        Halt::answer(self.list(txn).signed_up_again(&somebody, &word).await)
    }

    async fn clients(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskClients,
    ) -> Answer<Clients> {
        let txn = txn_of(call, transaction)?;
        let projects = self.0.service::<dyn Projects>(txn.scope()).await;
        let projects = projects.map_err(unanswered)?;
        let is_own = projects.find(call, asked.project).await?.is_ok();
        let separate = !is_own || self.list(txn).are_separate().await.map_err(unanswered)?;
        Ok(Clients { separate })
    }
}

/// The answer of a question. Nothing refuses one.
fn never_refused<T>(found: Result<T, Halt>) -> Answer<T> {
    let found = Halt::answer(found)?;
    found.map_err(|refused| CallError::permanent("refused", refused.message))
}
