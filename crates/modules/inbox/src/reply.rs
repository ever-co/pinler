// SPDX-License-Identifier: Apache-2.0
//! The right to write back. Somebody who wrote may get an answer, until the last thing they say is "never again".

use std::collections::{HashMap, HashSet};

use ever_pinler_core::contract::Answer;
use ever_pinler_core::id::ContactId;
use ever_pinler_db::{DbErr, TenantTxn, unanswered};
use ever_pinler_inbox_api::{Conversation, NeverAgain, NoReply, ReplyProof};
use ever_pinler_people_api::MAX_PEOPLE;
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, FromQueryResult, QuerySelect as _, Select};
use time::OffsetDateTime;

use crate::persons::{Persons, Somebody};
use crate::store::messages::is_a_word;
use crate::store::{conversations, workspace};
use crate::tables::kinds::{AnswerClass, SenderProof};
use crate::tables::message;
use crate::tables::message::Column as C;

/// Who said something, and when.
#[derive(Debug, FromQueryResult)]
struct Word {
    project_id: Uuid,
    contact_id: Uuid,
    writer_id: Option<Uuid>,
    happened_at: OffsetDateTime,
    taken_at: OffsetDateTime,
}

impl Word {
    /// Whether this person wrote it themselves, from an address of their own.
    fn is_by(&self, who: &Somebody) -> bool {
        let is_theirs = |id| who.ids.contains(&ContactId(id));
        self.project_id == who.project.uuid() && self.writer_id.is_some_and(is_theirs)
    }

    /// Whether it stands in a conversation with this person.
    fn is_with(&self, who: &Somebody) -> bool {
        self.project_id == who.project.uuid() && who.ids.contains(&ContactId(self.contact_id))
    }
}

fn words_in(txn: &TenantTxn, people: &[Somebody]) -> Select<message::Entity> {
    let projects: HashSet<Uuid> = people.iter().map(|who| who.project.uuid()).collect();
    message::Entity::find()
        .select_only()
        .columns([
            C::ProjectId,
            C::ContactId,
            C::WriterId,
            C::HappenedAt,
            C::TakenAt,
        ])
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::ProjectId.is_in(projects))
}

/// What each of these people last said about hearing from us no more, in the order of the question. A sorting that is not
/// sure counts too, and so does one of a colleague in their conversation: silence for a day is the smaller mistake.
async fn never_again(
    txn: &TenantTxn,
    people: &[Somebody],
) -> Result<Vec<Option<NeverAgain>>, DbErr> {
    let ids = people.iter().flat_map(|who| &who.ids);
    let ids: HashSet<Uuid> = ids.map(|id| id.uuid()).collect();
    let theirs = Condition::any()
        .add(C::ContactId.is_in(ids.clone()))
        .add(C::WriterId.is_in(ids.clone()));
    let never: Vec<Word> = words_in(txn, people)
        .filter(C::Class.eq(AnswerClass::NeverAgain))
        .filter(theirs)
        .into_model()
        .all(txn.conn())
        .await?;
    let Some(first) = never.iter().map(|word| word.happened_at).min() else {
        return Ok(vec![None; people.len()]);
    };
    // Only their own mail, which their server calls genuine, takes it back.
    let says_something_else = Condition::any()
        .add(C::Class.is_null())
        .add(C::Class.ne(AnswerClass::NeverAgain));
    let later: Vec<Word> = words_in(txn, people)
        .filter(is_a_word())
        .filter(C::WriterId.is_in(ids))
        .filter(C::SenderProof.eq(SenderProof::Proven))
        .filter(C::LeftOut.eq(false))
        .filter(C::HappenedAt.gt(first))
        .filter(says_something_else)
        .into_model()
        .all(txn.conn())
        .await?;
    let of_one = |who: &Somebody| {
        let theirs = || {
            never
                .iter()
                .filter(|word| word.is_with(who) || word.is_by(who))
        };
        let at = theirs().map(|word| word.happened_at).max()?;
        // The date in a mail can be wrong. So what takes it back came here after it too.
        let taken_at = theirs().map(|word| word.taken_at).max()?;
        let is_later = |word: &Word| word.happened_at > at && word.taken_at >= taken_at;
        let wrote_since = later.iter().any(|word| word.is_by(who) && is_later(word));
        Some(NeverAgain { at, wrote_since })
    };
    Ok(people.iter().map(of_one).collect())
}

/// What one person last said about it, under any id they have in this project.
pub(crate) async fn said_never(
    persons: Persons<'_>,
    project: ProjectId,
    contact: ContactId,
) -> Answer<Option<NeverAgain>> {
    let who = persons.every_id(project, &[contact]).await?;
    let never = never_again(persons.txn, &who).await.map_err(unanswered)?;
    Ok(never.into_iter().flatten().next())
}

/// The right to answer in a conversation, or why there is none.
pub(crate) async fn proof(
    persons: Persons<'_>,
    conversation: &Conversation,
) -> Answer<Result<ReplyProof, NoReply>> {
    let never = said_never(persons, conversation.project, conversation.contact).await?;
    Ok(ReplyProof::issue(conversation, never))
}

/// What the people of these proofs last said about it, each under the id of the proof.
async fn all_said_never(
    persons: Persons<'_>,
    proofs: &[ReplyProof],
) -> Answer<HashMap<(ProjectId, ContactId), NeverAgain>> {
    let mut asked: HashMap<ProjectId, HashSet<ContactId>> = HashMap::new();
    for proof in proofs {
        let of_project = asked.entry(proof.project()).or_default();
        of_project.insert(proof.contact());
    }
    let mut found = HashMap::new();
    for (project, contacts) in asked {
        let contacts: Vec<ContactId> = contacts.into_iter().collect();
        for some in contacts.chunks(MAX_PEOPLE) {
            let people = persons.every_id(project, some).await?;
            let never = never_again(persons.txn, &people).await;
            let never = never.map_err(unanswered)?;
            let said = some.iter().zip(never);
            found.extend(said.filter_map(|(id, never)| Some(((project, *id), never?))));
        }
    }
    Ok(found)
}

/// For each of these proofs nothing while it holds, or why it does no more.
pub(crate) async fn ended(
    persons: Persons<'_>,
    proofs: &[ReplyProof],
) -> Answer<Vec<Option<NoReply>>> {
    let txn = persons.txn;
    let ids = proofs.iter().map(|proof| proof.conversation().uuid());
    let rows = conversations::by_ids(txn, None, ids).await;
    let found = conversations::whole(txn, rows.map_err(unanswered)?).await;
    let found = found.map_err(unanswered)?.into_iter();
    let found: HashMap<_, Conversation> = found.map(|one| (one.id, one)).collect();
    let words = words(txn, proofs).await.map_err(unanswered)?;
    let never = all_said_never(persons, proofs).await?;
    let ended = |proof: &ReplyProof| {
        let whose = (proof.project(), proof.contact());
        let conversation = found.get(&proof.conversation());
        let conversation = conversation.filter(|one| (one.project, one.contact) == whose);
        let named = (proof.message().uuid(), proof.conversation().uuid());
        // A proof is read back from JSON, so what it names is looked up and never believed.
        let Some(conversation) = conversation.filter(|_| words.contains(&named)) else {
            return Some(NoReply::NoConversation);
        };
        ReplyProof::issue(conversation, never.get(&whose).copied()).err()
    };
    Ok(proofs.iter().map(ended).collect())
}

/// Which of the messages these proofs name were written by the person, each with its conversation.
async fn words(txn: &TenantTxn, proofs: &[ReplyProof]) -> Result<HashSet<(Uuid, Uuid)>, DbErr> {
    let ids = proofs.iter().map(|proof| proof.message().uuid());
    let found: Vec<(Uuid, Uuid)> = message::Entity::find()
        .select_only()
        .column(C::Id)
        .column(C::ConversationId)
        .filter(C::WorkspaceId.eq(workspace(txn)))
        .filter(C::Id.is_in(ids))
        .filter(is_a_word())
        .into_tuple()
        .all(txn.conn())
        .await?;
    Ok(found.into_iter().collect())
}
