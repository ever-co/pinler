// SPDX-License-Identifier: Apache-2.0
//! The saved versions of a template, each with the last word about its yes.

use std::collections::BTreeMap;

use ever_pinler_db::{DbErr, TenantTxn};
use sea_orm::entity::prelude::*;
use sea_orm::{
    DerivePartialModel, FromQueryResult, JoinType, QueryOrder as _, QuerySelect as _,
    QueryTrait as _,
};
use time::OffsetDateTime;

use crate::items::Page;
use crate::tables::{approval, item, text, version};

/// The last yes to each version, or its withdrawal.
pub(crate) type LastWords = BTreeMap<Uuid, approval::Model>;

/// A version without its words, which can be long.
#[derive(Debug, Clone, PartialEq, DerivePartialModel)]
#[sea_orm(entity = "version::Entity")]
pub(crate) struct Head {
    pub(crate) id: Uuid,
    pub(crate) language: String,
    pub(crate) number: i32,
    pub(crate) fields: Vec<String>,
    pub(crate) created_by: Json,
    pub(crate) created_at: OffsetDateTime,
}

impl From<&version::Model> for Head {
    fn from(version: &version::Model) -> Self {
        Self {
            id: version.id,
            language: version.language.clone(),
            number: version.number,
            fields: version.fields.clone(),
            created_by: version.created_by.clone(),
            created_at: version.created_at,
        }
    }
}

/// The versions of a template, or of one of its languages.
fn of_item(item: &item::Model, language: Option<&str>) -> Select<version::Entity> {
    let mut found = version::Entity::find()
        .filter(version::Column::WorkspaceId.eq(item.workspace_id))
        .filter(version::Column::ItemId.eq(item.id));
    if let Some(language) = language {
        found = found.filter(version::Column::Language.eq(language));
    }
    found
}

/// A page of the versions, the newest first.
pub(crate) async fn list(
    txn: &TenantTxn,
    item: &item::Model,
    language: Option<&str>,
    page: Page,
) -> Result<Vec<Head>, DbErr> {
    of_item(item, language)
        .order_by_desc(version::Column::CreatedAt)
        .order_by_desc(version::Column::Number)
        .order_by_asc(version::Column::Language)
        .limit(page.limit)
        .offset(page.offset)
        .into_partial_model()
        .all(txn.conn())
        .await
}

pub(crate) async fn count(
    txn: &TenantTxn,
    item: &item::Model,
    language: Option<&str>,
) -> Result<u64, DbErr> {
    of_item(item, language).count(txn.conn()).await
}

/// One version of a template.
pub(crate) async fn find(
    txn: &TenantTxn,
    item: &item::Model,
    id: Uuid,
) -> Result<Option<version::Model>, DbErr> {
    let found = of_item(item, None).filter(version::Column::Id.eq(id));
    found.one(txn.conn()).await
}

/// These versions of a template, by their ids. One that is not there is left out.
pub(crate) async fn find_all(
    txn: &TenantTxn,
    item: &item::Model,
    ids: impl IntoIterator<Item = Uuid>,
) -> Result<BTreeMap<Uuid, version::Model>, DbErr> {
    let found = of_item(item, None).filter(version::Column::Id.is_in(ids));
    let found = found.all(txn.conn()).await?.into_iter();
    Ok(found.map(|version| (version.id, version)).collect())
}

/// The same without their words, in the order of their languages.
pub(super) async fn heads(
    txn: &TenantTxn,
    item: &item::Model,
    ids: Vec<Uuid>,
) -> Result<Vec<Head>, DbErr> {
    of_item(item, None)
        .filter(version::Column::Id.is_in(ids))
        .order_by_asc(version::Column::Language)
        .into_partial_model()
        .all(txn.conn())
        .await
}

/// What was said last about each of these versions. One nobody said yes to is left out.
pub(crate) async fn last_words(txn: &TenantTxn, versions: &[Uuid]) -> Result<LastWords, DbErr> {
    let said = approval::Entity::find()
        .filter(approval::Column::WorkspaceId.eq(txn.scope().workspace().uuid()))
        .filter(approval::Column::VersionId.is_in(versions.iter().copied()))
        .order_by_asc(approval::Column::At)
        .order_by_asc(approval::Column::Id)
        .all(txn.conn())
        .await?;
    // A later row takes the place of an earlier one.
    Ok(said.into_iter().map(|row| (row.version_id, row)).collect())
}

/// The newest approved version of a language that has none in use, and who took its approval back.
#[derive(Debug, Clone, PartialEq, FromQueryResult)]
pub(crate) struct Ended {
    pub(crate) language: String,
    pub(crate) id: Uuid,
    pub(crate) number: i32,
    pub(crate) by: Json,
    pub(crate) at: OffsetDateTime,
}

/// The languages of a template with no version in use, because somebody took the approval back.
pub(crate) async fn ended(txn: &TenantTxn, item: &item::Model) -> Result<Vec<Ended>, DbErr> {
    let without_one = text::Entity::find()
        .select_only()
        .column(text::Column::Language)
        .filter(text::Column::WorkspaceId.eq(item.workspace_id))
        .filter(text::Column::ItemId.eq(item.id))
        .filter(text::Column::ApprovedVersionId.is_null())
        .into_query();
    let of_a_version = version::Entity::belongs_to(approval::Entity)
        .from((version::Column::WorkspaceId, version::Column::Id))
        .to((approval::Column::WorkspaceId, approval::Column::VersionId));
    of_item(item, None)
        .select_only()
        .distinct_on([version::Column::Language.as_column_ref()])
        .column(version::Column::Language)
        .column(version::Column::Id)
        .column(version::Column::Number)
        .column(approval::Column::By)
        .column(approval::Column::At)
        .join(JoinType::InnerJoin, of_a_version.into())
        .filter(version::Column::Language.in_subquery(without_one))
        .order_by_asc(version::Column::Language)
        .order_by_desc(version::Column::Number)
        .order_by_desc(approval::Column::At)
        .order_by_desc(approval::Column::Id)
        .into_model()
        .all(txn.conn())
        .await
}

/// The version of the same language with the next lower number.
pub(crate) async fn before(
    txn: &TenantTxn,
    item: &item::Model,
    version: &version::Model,
) -> Result<Option<version::Model>, DbErr> {
    of_item(item, Some(&version.language))
        .filter(version::Column::Number.lt(version.number))
        .order_by_desc(version::Column::Number)
        .one(txn.conn())
        .await
}
