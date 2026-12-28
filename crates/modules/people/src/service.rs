// SPDX-License-Identifier: Apache-2.0
//! What other modules ask about people. Each answer is about one project and holds what that project learned.

use ever_pinler_core::async_trait;
use ever_pinler_core::contract::{Answer, Call, CallError};
use ever_pinler_core::problem::Problem;
use ever_pinler_core::transaction::Transaction;
use ever_pinler_db::{TenantTxn, unanswered};
use ever_pinler_module_api::ModuleContext;
use ever_pinler_people_api::{
    AskContacts, AskKnownBy, ChangeTags, Contact, ContactId, Contacts, FactId, Facts, FactsOfOne,
    FindContact, FindOrCreate, FoundPerson, KnownBy, MergeContacts, OneContact, OutreachProof,
    PersonField, PutFacts, ReadContact, ReadContacts, ReadFacts, TagsChanged, ToSend,
    UpdateContact, person_not_found,
};
use ever_pinler_projects_api::ProjectId;

use crate::facts::is_of_the_people;
use crate::people::{Halt, People};

/// The people of a project in the transaction of a caller, which has to be for the workspace of the call.
pub(crate) fn people<'a>(
    cx: &'a ModuleContext,
    call: &Call,
    transaction: &'a dyn Transaction,
    project: ProjectId,
) -> Answer<People<'a>> {
    let txn = TenantTxn::of_caller(transaction).map_err(unanswered)?;
    if txn.scope() != &call.scope()? {
        let log = "the transaction is for another workspace than the call";
        return Err(CallError::permanent("other_workspace", log));
    }
    Ok(People { cx, txn, project })
}

pub(crate) async fn begin(cx: &ModuleContext, call: &Call) -> Answer<TenantTxn> {
    cx.txn(&call.scope()?).await.map_err(unanswered)
}

/// `people.contacts@1`.
pub(crate) struct ContactsService(pub(crate) ModuleContext);

impl ContactsService {
    /// The people these ids lead to, each with the id that was asked for.
    async fn read_all(
        &self,
        call: &Call,
        project: ProjectId,
        contacts: &[ContactId],
    ) -> Answer<Vec<(ContactId, Contact)>> {
        let txn = begin(&self.0, call).await?;
        let people = People {
            cx: &self.0,
            txn: &txn,
            project,
        };
        let found = people.read(contacts).await.map_err(unanswered)?;
        let found = found.into_iter();
        Ok(found.map(|(id, whole)| (id, whole.contact())).collect())
    }
}

#[async_trait]
impl Contacts for ContactsService {
    async fn find_or_create(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        wanted: FindOrCreate,
    ) -> Answer<Result<FoundPerson, Problem>> {
        let people = people(&self.0, call, transaction, wanted.project)?;
        Halt::answer(people.find_or_create(&wanted).await)
    }

    async fn find(&self, call: &Call, wanted: FindContact) -> Answer<Option<Contact>> {
        let txn = begin(&self.0, call).await?;
        let people = People {
            cx: &self.0,
            txn: &txn,
            project: wanted.project,
        };
        let found = Halt::answer(people.find(&wanted.whom).await)?;
        // Nothing refuses this question.
        Ok(found.ok().flatten())
    }

    async fn read(&self, call: &Call, wanted: ReadContacts) -> Answer<Vec<ReadContact>> {
        wanted.check()?;
        let found = self
            .read_all(call, wanted.project, &wanted.contacts)
            .await?;
        let found = found.into_iter();
        let found = found.map(|(asked, contact)| ReadContact { asked, contact });
        Ok(found.collect())
    }

    async fn update(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        update: UpdateContact,
    ) -> Answer<Result<Contact, Problem>> {
        update.actor.needs_somebody()?;
        let people = people(&self.0, call, transaction, update.project)?;
        Halt::answer(people.update(&update).await)
    }

    async fn tag(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        change: ChangeTags,
    ) -> Answer<Result<TagsChanged, Problem>> {
        let people = people(&self.0, call, transaction, change.project)?;
        let given = match change.check()? {
            Ok(given) => given,
            Err(problem) => return Ok(Err(problem)),
        };
        Halt::answer(people.tag(&change, &given).await)
    }

    async fn merge(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        merge: MergeContacts,
    ) -> Answer<Result<Contact, Problem>> {
        merge.actor.needs_somebody()?;
        let people = people(&self.0, call, transaction, merge.project)?;
        Halt::answer(people.merge(&merge).await)
    }

    async fn to_send(&self, call: &Call, wanted: AskContacts) -> Answer<Vec<ToSend>> {
        wanted.check()?;
        let found = self
            .read_all(call, wanted.project, &wanted.contacts)
            .await?;
        let found = found.into_iter();
        Ok(found
            .map(|(asked, contact)| contact.to_send(asked))
            .collect())
    }

    async fn outreach_proof(
        &self,
        call: &Call,
        wanted: OneContact,
    ) -> Answer<Result<OutreachProof, Problem>> {
        let found = self
            .read_all(call, wanted.project, &[wanted.contact])
            .await?;
        let contact = found.first().ok_or_else(person_not_found);
        Ok(contact.and_then(|(_, contact)| OutreachProof::issue(wanted.project, contact)))
    }

    async fn known_by(&self, call: &Call, asked: AskKnownBy) -> Answer<Vec<KnownBy>> {
        asked.check()?;
        let txn = begin(&self.0, call).await?;
        let people = people(&self.0, call, &txn, asked.project)?;
        people.known_by(&asked.who).await
    }

    async fn known_by_here(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        asked: AskKnownBy,
    ) -> Answer<Vec<KnownBy>> {
        asked.check()?;
        let people = people(&self.0, call, transaction, asked.project)?;
        people.known_by(&asked.who).await
    }
}

/// `people.facts@1`.
pub(crate) struct FactsService(pub(crate) ModuleContext);

/// The fields the other modules declared. A fact can be in one of them, about a person or a company.
pub(crate) async fn fields_of_others(cx: &ModuleContext, call: &Call) -> Answer<Vec<PersonField>> {
    let scope = call.scope()?;
    let others = cx.declared::<PersonField>(&scope).all().await;
    let others = others.map_err(|error| CallError::retry("database", error.to_string()))?;
    let others = others.into_iter().map(|said| said.what);
    let others = others.filter(|field| !is_of_the_people(field.name.as_str()));
    Ok(others.collect())
}

#[async_trait]
impl Facts for FactsService {
    async fn put(
        &self,
        call: &Call,
        transaction: &dyn Transaction,
        put: PutFacts,
    ) -> Answer<Result<Vec<FactId>, Problem>> {
        let people = people(&self.0, call, transaction, put.project)?;
        // Beside theirs, what this module knows about everybody and the own fields of the project.
        let mut declared = people.declared_fields().await.map_err(unanswered)?;
        declared.extend(fields_of_others(&self.0, call).await?);
        let facts = match put.check(&declared)? {
            Ok(facts) => facts,
            Err(problem) => return Ok(Err(problem)),
        };
        Halt::answer(people.put_facts(&put, facts).await)
    }

    async fn read(&self, call: &Call, wanted: ReadFacts) -> Answer<Vec<FactsOfOne>> {
        wanted.check()?;
        let txn = begin(&self.0, call).await?;
        let people = People {
            cx: &self.0,
            txn: &txn,
            project: wanted.project,
        };
        let known = people.read_facts(&wanted.contacts, &wanted.names).await;
        known.map_err(unanswered)
    }
}
