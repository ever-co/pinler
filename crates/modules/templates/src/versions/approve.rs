// SPDX-License-Identifier: Apache-2.0
//! Asking for a yes to versions, the yes, and taking one back.

use std::collections::BTreeMap;

use ever_pinler_approval_mark::fingerprint;
use ever_pinler_approvals_api::{Approval, Covers, Fingerprint};
use ever_pinler_core::id::IdGenerator;
use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::ActiveValue::Set;
use sea_orm::entity::prelude::*;
use sea_orm::{Condition, JoinType, QueryOrder as _, QuerySelect as _, RelationDef};
use serde_json::json;

use super::read::{Head, find_all, heads};
use crate::items::Moment;
use crate::tables::{approval, item, text, version};
use crate::texts::StoredWords;

/// A version somebody asked a yes for, beside the draft of its language.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Waiting {
    pub(crate) version: version::Model,
    /// The version in use, which a yes takes the place of.
    pub(crate) in_use: Option<Uuid>,
    /// Whether the draft says something else already.
    pub(crate) has_newer_draft: bool,
}

/// The versions of a template that wait for a yes, in the order of their languages.
pub(crate) async fn waiting(txn: &TenantTxn, item: &item::Model) -> Result<Vec<Waiting>, DbErr> {
    let drafts = text::Entity::find()
        .filter(text::Column::WorkspaceId.eq(item.workspace_id))
        .filter(text::Column::ItemId.eq(item.id))
        .filter(text::Column::AskedVersionId.is_not_null())
        .order_by_asc(text::Column::Language)
        .all(txn.conn())
        .await?;
    let asked = drafts.iter().filter_map(|draft| draft.asked_version_id);
    let mut versions = find_all(txn, item, asked).await?;
    let of_a_draft = |draft: &text::Model| {
        let version = versions.remove(&draft.asked_version_id?)?;
        Some(Waiting {
            has_newer_draft: StoredWords::of_draft(draft) != StoredWords::of_version(&version),
            in_use: draft.approved_version_id,
            version,
        })
    };
    Ok(drafts.iter().filter_map(of_a_draft).collect())
}

/// The language and the number of each version that waits, by its template, in the order of the languages.
pub(crate) async fn numbers_waiting(
    txn: &TenantTxn,
    items: &[Uuid],
) -> Result<BTreeMap<Uuid, Vec<(String, i32)>>, DbErr> {
    // From the few drafts and not from the versions, of which a template can have thousands.
    let waiting = text::Entity::find()
        .select_only()
        .column(text::Column::ItemId)
        .column(text::Column::Language)
        .column(version::Column::Number)
        .join(JoinType::InnerJoin, version_asked_for())
        .filter(text::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(text::Column::ItemId.is_in(items.iter().copied()))
        .order_by_asc(text::Column::Language);
    let waiting: Vec<(Uuid, String, i32)> = waiting.into_tuple().all(txn.conn()).await?;
    let mut of_items = BTreeMap::<_, Vec<_>>::new();
    for (item, language, number) in waiting {
        let of_item = of_items.entry(item).or_default();
        of_item.push((language, number));
    }
    Ok(of_items)
}

fn version_asked_for() -> RelationDef {
    text::Entity::belongs_to(version::Entity)
        .from((text::Column::WorkspaceId, text::Column::AskedVersionId))
        .to((version::Column::WorkspaceId, version::Column::Id))
        .into()
}

/// Asks a yes for a version, in the place of the one that waited in its language. One that says what the version in use
/// says needs none. `true`: it waits for a yes since this call.
pub(crate) async fn ask(
    txn: &TenantTxn,
    draft: &text::Model,
    version: &version::Model,
) -> Result<bool, DbErr> {
    let in_use: Option<String> = match draft.approved_version_id {
        Some(in_use) => {
            let in_use = version::Entity::find_by_id((draft.workspace_id, in_use));
            let mark = in_use.select_only().column(version::Column::Mark);
            mark.into_tuple().one(txn.conn()).await?
        }
        None => None,
    };
    let needs_a_yes = in_use.as_ref() != Some(&version.mark);
    note_asked(txn, draft, needs_a_yes.then_some(version.id)).await?;
    Ok(needs_a_yes && draft.asked_version_id != Some(version.id))
}

/// Asks no more for a yes to these versions, and answers those that waited until now.
pub(crate) async fn take_back_question(
    txn: &TenantTxn,
    item: &item::Model,
    versions: &[Uuid],
) -> Result<Vec<Head>, DbErr> {
    let waits = Condition::all()
        .add(text::Column::WorkspaceId.eq(item.workspace_id))
        .add(text::Column::ItemId.eq(item.id))
        .add(text::Column::AskedVersionId.is_in(versions.iter().copied()));
    let waiting: Vec<Uuid> = text::Entity::find()
        .select_only()
        .column(text::Column::AskedVersionId)
        .filter(waits.clone())
        .into_tuple()
        .all(txn.conn())
        .await?;
    let values = text::ActiveModel {
        asked_version_id: Set(None),
        ..Default::default()
    };
    text::Entity::update_many()
        .set(values)
        .filter(waits)
        .exec(txn.conn())
        .await?;
    heads(txn, item, waiting).await
}

/// Asks no more for a yes to the words of a draft that somebody put away. A version that says something else goes on
/// waiting.
pub(crate) async fn stop_asking(txn: &TenantTxn, put_away: &text::Model) -> Result<(), DbErr> {
    let Some(asked) = put_away.asked_version_id else {
        return Ok(());
    };
    let asked = version::Entity::find_by_id((put_away.workspace_id, asked));
    let asked = asked.one(txn.conn()).await?;
    let says_the_same = asked.is_some_and(|version| {
        StoredWords::of_version(&version) == StoredWords::of_draft(put_away)
    });
    if says_the_same {
        note_asked(txn, put_away, None).await?;
    }
    Ok(())
}

async fn note_asked(
    txn: &TenantTxn,
    draft: &text::Model,
    version: Option<Uuid>,
) -> Result<(), DbErr> {
    let values = text::ActiveModel {
        asked_version_id: Set(version),
        ..Default::default()
    };
    text::Entity::update_many()
        .set(values)
        .filter(text::Column::WorkspaceId.eq(draft.workspace_id))
        .filter(text::Column::ItemId.eq(draft.item_id))
        .filter(text::Column::Language.eq(&draft.language))
        .exec(txn.conn())
        .await?;
    Ok(())
}

/// What one yes to all of these stands for.
pub(crate) fn covers(waiting: &[Waiting]) -> Result<Covers, DbErr> {
    let marks = waiting.iter().map(|one| {
        let mark = Fingerprint::parse(one.version.mark.as_str());
        mark.map_err(|error| DbErr::Json(error.to_string()))
    });
    Ok(Covers::texts(marks.collect::<Result<_, _>>()?))
}

/// The mark of what a yes would stand for, as the page shows it and the button sends it back.
pub(crate) fn shown(waiting: &[Waiting]) -> Result<Fingerprint, DbErr> {
    fingerprint(&covers(waiting)?).map_err(|error| DbErr::Json(error.to_string()))
}

/// Notes the yes and puts each version in use. `false`: another version came into use since these were read, and the
/// transaction has to be taken back.
pub(crate) async fn put_in_use(
    txn: &TenantTxn,
    waiting: &[Waiting],
    approval: &Approval,
    by: &Moment,
    ids: &dyn IdGenerator,
) -> Result<bool, DbErr> {
    let covers = serde_json::to_value(approval.covers());
    let covers = covers.map_err(|error| DbErr::Json(error.to_string()))?;
    for one in waiting {
        if !points_to(txn, &one.version, one.in_use, Some(one.version.id)).await? {
            return Ok(false);
        }
        let row = approval::ActiveModel {
            workspace_id: Set(one.version.workspace_id),
            id: Set(ids.next()),
            version_id: Set(one.version.id),
            covers: Set(covers.clone()),
            fingerprint: Set(approval.fingerprint().as_str().to_owned()),
            by: Set(by.by.clone()),
            at: Set(by.at),
            source: Set(None),
            withdraws: Set(None),
        };
        let row = approval::Entity::insert(row);
        row.exec_without_returning(txn.conn()).await?;
    }
    Ok(true)
}

/// Takes the yes to a version back. When it is in use, its language has none in use from then on. Nobody is asked for
/// another yes before somebody saves the text as a version again.
pub(crate) async fn withdraw(
    txn: &TenantTxn,
    version: &version::Model,
    yes: &approval::Model,
    by: &Moment,
    id: Uuid,
) -> Result<(), DbErr> {
    points_to(txn, version, Some(version.id), None).await?;
    let row = approval::ActiveModel {
        workspace_id: Set(version.workspace_id),
        id: Set(id),
        version_id: Set(version.id),
        covers: Set(json!({})),
        fingerprint: Set(yes.fingerprint.clone()),
        by: Set(by.by.clone()),
        at: Set(by.at),
        source: Set(None),
        withdraws: Set(Some(yes.id)),
    };
    let row = approval::Entity::insert(row);
    row.exec_without_returning(txn.conn()).await?;
    Ok(())
}

/// Changes which version of a language is in use, when it is still the one that was read. A version that comes into use
/// waits no more.
async fn points_to(
    txn: &TenantTxn,
    version: &version::Model,
    from: Option<Uuid>,
    to: Option<Uuid>,
) -> Result<bool, DbErr> {
    let column = text::Column::ApprovedVersionId;
    let was_read = match from {
        Some(version) => column.eq(version),
        None => column.is_null(),
    };
    let mut values = text::ActiveModel {
        approved_version_id: Set(to),
        ..Default::default()
    };
    if to.is_some() {
        values.asked_version_id = Set(None);
    }
    let changed = text::Entity::update_many()
        .set(values)
        .filter(text::Column::WorkspaceId.eq(version.workspace_id))
        .filter(text::Column::ItemId.eq(version.item_id))
        .filter(text::Column::Language.eq(&version.language))
        .filter(was_read)
        .exec(txn.conn())
        .await?;
    Ok(changed.rows_affected == 1)
}
