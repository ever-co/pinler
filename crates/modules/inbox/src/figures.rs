// SPDX-License-Identifier: Apache-2.0
//! How many people answered, and what they want. A person counts once for each thing that is asked about, with the class
//! of their first answer as it is now.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use ever_pinler_inbox_api::{AnswerClass, Answers, AnswersAbout, Measured, NotMeasured, SenderId};
use ever_pinler_projects_api::ProjectId;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _, QueryTrait as _};
use time::OffsetDateTime;

use crate::store::covered::read_spans;
use crate::store::messages::is_a_word;
use crate::store::workspace;
use crate::tables::kinds::{self, Direction};
use crate::tables::message::Column as C;
use crate::tables::{conversation, message};

/// The messages that belong to this: a mail of ours, or an answer to one.
fn belongs(txn: &TenantTxn, project: ProjectId, about: &AnswersAbout) -> Condition {
    let own = Condition::all()
        .add(C::WorkspaceId.eq(workspace(txn)))
        .add(C::ProjectId.eq(project.uuid()));
    match about {
        AnswersAbout::Record(record) => {
            use conversation::Column as O;
            let of_record = conversation::Entity::find()
                .select_only()
                .column(O::Id)
                .filter(O::WorkspaceId.eq(workspace(txn)))
                .filter(O::ProjectId.eq(project.uuid()))
                .filter(O::RecordId.eq(record.id))
                .filter(O::RecordKind.eq(record.kind.as_str()))
                .filter(O::RecordModule.eq(record.module.as_str()));
            own.add(C::ConversationId.in_subquery(of_record.into_query()))
        }
        AnswersAbout::Group(group) => own.add(C::GroupId.eq(group.uuid())),
        AnswersAbout::Version(version) => own
            .add(C::VersionId.eq(version.id))
            .add(C::VersionKind.eq(version.kind.as_str()))
            .add(C::VersionModule.eq(version.module.as_str())),
    }
}

/// The people who answered this.
pub(crate) async fn answers(
    txn: &TenantTxn,
    project: ProjectId,
    about: AnswersAbout,
    now: OffsetDateTime,
) -> Result<Answers, DbErr> {
    let first: Vec<(Option<kinds::AnswerClass>, Option<bool>)> = message::Entity::find()
        .select_only()
        .column(C::Class)
        .column(C::Sure)
        .filter(belongs(txn, project, &about))
        .filter(is_a_word())
        .filter(C::AnswersId.is_not_null())
        .distinct_on([C::ContactId])
        .order_by_asc(C::ContactId)
        .order_by_asc(C::HappenedAt)
        .order_by_asc(C::Id)
        .into_tuple()
        .all(txn.conn())
        .await?;
    let people = u32::try_from(first.len()).unwrap_or(u32::MAX);
    let mut classes: BTreeMap<AnswerClass, u32> = BTreeMap::new();
    let mut not_sorted = 0;
    for (class, sure) in first {
        match class.filter(|_| sure == Some(true)) {
            Some(class) => *classes.entry(class.into()).or_default() += 1,
            None => not_sorted += 1,
        }
    }
    let measured = measured(txn, project, &about, now).await?;
    Ok(Answers {
        about,
        people,
        classes,
        not_sorted,
        measured,
    })
}

/// From when on the figure counts: since the answers to the first of its senders were read.
async fn measured(
    txn: &TenantTxn,
    project: ProjectId,
    about: &AnswersAbout,
    now: OffsetDateTime,
) -> Result<Measured, DbErr> {
    let senders: Vec<Option<Uuid>> = message::Entity::find()
        .select_only()
        .column(C::SenderId)
        .distinct()
        .filter(belongs(txn, project, about))
        .filter(C::Direction.eq(Direction::Ours))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let senders: Vec<SenderId> = senders.into_iter().flatten().map(SenderId).collect();
    if senders.is_empty() {
        return Ok(Measured::Not(NotMeasured::NothingSent));
    }
    let spans = read_spans(txn, project, &senders, now).await?;
    let since = spans.values().map(|span| span.since).min();
    Ok(since.map_or(Measured::Not(NotMeasured::NobodyReads), |at| {
        Measured::Since { at }
    }))
}
