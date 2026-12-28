// SPDX-License-Identifier: Apache-2.0
//! Keeping a draft. Nobody overwrites what they did not see: a save names the state it began at.

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::TryInsertResult;
use sea_orm::entity::prelude::*;
use sea_orm::sea_query::{Expr, ExprTrait as _};

use super::StoredWords;
use crate::items::Moment;
use crate::tables::{item, text};

/// What became of a change to a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    Yes,
    /// Somebody else changed it since it was read.
    ChangedMeanwhile,
}

impl Kept {
    const fn if_one(rows: u64) -> Self {
        if rows == 1 {
            Self::Yes
        } else {
            Self::ChangedMeanwhile
        }
    }
}

/// Begins the text of a template in a language it does not have.
pub(crate) async fn begin(
    txn: &TenantTxn,
    item: Uuid,
    language: &str,
    words: StoredWords,
    moment: &Moment,
) -> Result<Kept, DbErr> {
    let draft = text::ActiveModel {
        workspace_id: Set(txn.scope().workspace().uuid()),
        item_id: Set(item),
        language: Set(language.to_owned()),
        size: Set(words.size()),
        subject: Set(words.subject),
        preview: Set(words.preview),
        blocks: Set(words.blocks),
        revision: Set(1),
        approved_version_id: Set(None),
        asked_version_id: Set(None),
        made_from_version_id: Set(None),
        suggested_by: Set(None),
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
    };
    let added = text::Entity::insert(draft).on_conflict_do_nothing();
    let added = added.exec_without_returning(txn.conn()).await?;
    let kept = match added {
        TryInsertResult::Inserted(rows) => Kept::if_one(rows),
        TryInsertResult::Conflicted | TryInsertResult::Empty => Kept::ChangedMeanwhile,
    };
    if kept == Kept::Yes {
        note_change(txn, item, moment).await?;
    }
    Ok(kept)
}

/// Writes other words into a draft that still stands at the revision somebody read.
pub(crate) async fn keep(
    txn: &TenantTxn,
    draft: &text::Model,
    read: i32,
    words: StoredWords,
    moment: &Moment,
) -> Result<Kept, DbErr> {
    let values = text::ActiveModel {
        size: Set(words.size()),
        subject: Set(words.subject),
        preview: Set(words.preview),
        blocks: Set(words.blocks),
        suggested_by: Set(None),
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
        ..Default::default()
    };
    let changed = text::Entity::update_many()
        .set(values)
        .col_expr(
            text::Column::Revision,
            Expr::col(text::Column::Revision).add(1),
        )
        .filter(text::Column::WorkspaceId.eq(draft.workspace_id))
        .filter(text::Column::ItemId.eq(draft.item_id))
        .filter(text::Column::Language.eq(&draft.language))
        .filter(text::Column::Revision.eq(read))
        .exec(txn.conn())
        .await?;
    let kept = Kept::if_one(changed.rows_affected);
    if kept == Kept::Yes {
        note_change(txn, draft.item_id, moment).await?;
    }
    Ok(kept)
}

/// Takes a language away from a template.
pub(crate) async fn put_away(
    txn: &TenantTxn,
    draft: &text::Model,
    read: i32,
    moment: &Moment,
) -> Result<Kept, DbErr> {
    let gone = text::Entity::delete_many()
        .filter(text::Column::WorkspaceId.eq(draft.workspace_id))
        .filter(text::Column::ItemId.eq(draft.item_id))
        .filter(text::Column::Language.eq(&draft.language))
        .filter(text::Column::Revision.eq(read))
        .filter(text::Column::ApprovedVersionId.is_null())
        .exec(txn.conn())
        .await?;
    let kept = Kept::if_one(gone.rows_affected);
    if kept == Kept::Yes {
        note_change(txn, draft.item_id, moment).await?;
    }
    Ok(kept)
}

/// The template moves to the top of the list. Its own revision stays: whoever renames it now overwrites no words.
async fn note_change(txn: &TenantTxn, item: Uuid, moment: &Moment) -> Result<(), DbErr> {
    let values = item::ActiveModel {
        changed_by: Set(moment.by.clone()),
        changed_at: Set(moment.at),
        ..Default::default()
    };
    item::Entity::update_many()
        .set(values)
        .filter(item::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(item::Column::Id.eq(item))
        .exec(txn.conn())
        .await?;
    Ok(())
}
