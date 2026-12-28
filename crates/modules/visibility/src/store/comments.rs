// SPDX-License-Identifier: Apache-2.0
//! The comments on the prompts and answers of a project.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, QueryOrder as _, QuerySelect as _};
use time::OffsetDateTime;

use crate::tables::answers::answer;
use crate::tables::setup::prompt;
use crate::tables::work::comment;

/// What a comment is about, as the table names it.
pub(crate) const PROMPT: &str = "prompt";
pub(crate) const ANSWER: &str = "answer";

/// Which comments of a project.
pub(crate) struct Wanted<'a> {
    pub(crate) project: Uuid,
    /// The kind of what they are about, and its id; all of them without.
    pub(crate) kind: Option<&'a str>,
    pub(crate) subject: Option<Uuid>,
    /// Only those somebody was asked to act on and did not yet.
    pub(crate) open: bool,
    /// Older than this one.
    pub(crate) after: Option<(OffsetDateTime, Uuid)>,
    pub(crate) most: u64,
}

/// The comments, the newest first.
pub(crate) async fn comments(
    txn: &TenantTxn,
    wanted: &Wanted<'_>,
) -> Result<Vec<comment::Model>, DbErr> {
    let mut found = comment::Entity::find()
        .filter(comment::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(comment::Column::ProjectId.eq(wanted.project))
        .filter(comment::Column::SubjectKind.is_in([PROMPT, ANSWER]));
    if let Some(kind) = wanted.kind {
        found = found.filter(comment::Column::SubjectKind.eq(kind));
    }
    if let Some(id) = wanted.subject {
        found = found.filter(comment::Column::SubjectId.eq(id.to_string()));
    }
    if wanted.open {
        found = found
            .filter(comment::Column::AssigneeId.is_not_null())
            .filter(comment::Column::DoneAt.is_null());
    }
    if let Some((at, id)) = wanted.after {
        found = found.filter(
            Condition::any().add(comment::Column::CreatedAt.lt(at)).add(
                Condition::all()
                    .add(comment::Column::CreatedAt.eq(at))
                    .add(comment::Column::Id.lt(id)),
            ),
        );
    }
    found
        .order_by_desc(comment::Column::CreatedAt)
        .order_by_desc(comment::Column::Id)
        .limit(wanted.most)
        .all(txn.conn())
        .await
}

pub(crate) async fn comment_of(
    txn: &TenantTxn,
    project: Uuid,
    id: Uuid,
) -> Result<Option<comment::Model>, DbErr> {
    comment::Entity::find_by_id(id)
        .filter(comment::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(comment::Column::ProjectId.eq(project))
        .one(txn.conn())
        .await
}

/// The question behind each prompt and answer that is still there, by the kind and the id.
pub(crate) async fn questions(
    txn: &TenantTxn,
    project: Uuid,
    subjects: &[(String, Uuid)],
) -> Result<BTreeMap<(String, Uuid), String>, DbErr> {
    let of = |kind: &str| -> Vec<Uuid> {
        let these = subjects.iter().filter(|(one, _)| one == kind);
        these.map(|(_, id)| *id).collect()
    };
    let answers: Vec<(Uuid, Uuid)> = answer::Entity::find()
        .select_only()
        .column(answer::Column::Id)
        .column(answer::Column::PromptId)
        .filter(answer::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(answer::Column::ProjectId.eq(project))
        .filter(answer::Column::Id.is_in(of(ANSWER)))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let prompts = of(PROMPT);
    let asked = answers.iter().map(|(_, prompt)| *prompt);
    let texts: Vec<(Uuid, String)> = prompt::Entity::find()
        .select_only()
        .column(prompt::Column::Id)
        .column(prompt::Column::Text)
        .filter(prompt::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(prompt::Column::ProjectId.eq(project))
        .filter(prompt::Column::Id.is_in(asked.chain(prompts.iter().copied())))
        .into_tuple()
        .all(txn.conn())
        .await?;
    let texts: BTreeMap<Uuid, String> = texts.into_iter().collect();
    let named = |kind: &str, id: Uuid, prompt: Uuid| {
        let text = texts.get(&prompt)?.clone();
        Some(((kind.to_owned(), id), text))
    };
    let of_prompts = prompts.iter().map(|id| named(PROMPT, *id, *id));
    let of_answers = answers
        .iter()
        .map(|(id, prompt)| named(ANSWER, *id, *prompt));
    Ok(of_prompts.chain(of_answers).flatten().collect())
}
